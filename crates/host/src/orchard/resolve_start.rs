// Decides: rights, start
//! A prediction and a launch use the same facts. Once a choice is approved, the
//! task and project defaults are deliberately outside the lookup.
use super::{Orchard, Reply, asks, beforehand::spending, blocking, show};
use crate::types::{
    Account, AccountKind, Agent, Asks, Billed, Budget, OfferedModel, Problem, Refusal,
};
use orchard_core::beforehand::{Decision, Model, Moment, Payer, decide};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum When {
    Propose,
    Confirm,
    Tap,
    Approved(Moment),
    Resume(Moment),
    Legacy(Moment),
}

#[derive(Default)]
pub(super) struct Step<'a> {
    pub name: &'a str,
    pub own: Option<&'a Agent>,
    pub task: Option<&'a Agent>,
    pub project: Option<&'a Agent>,
    pub workflow: Option<&'a str>,
    /// A stored yes, including an explicit choice of an account that names nobody.
    pub payer: Option<Option<&'a str>>,
    pub same: bool,
    /// Only a retained conversation of this tool and this sign-in can attest its model.
    pub conversation: Option<Option<&'a str>>,
    pub paused: bool,
    pub limited: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Resolved {
    pub agent: Agent,
    pub person: Option<String>,
    pub tool: AccountKind,
    pub pays: Billed,
    pub same: bool,
    pub recorded: bool,
    pub source: &'static str,
    pub may_spend: bool,
    /// A paused project and an unfunded step may be approved, but cannot run yet.
    pub wait: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Wait {
    pub why: String,
    pub model: Option<Model>,
    pub attempted: Option<Box<(Agent, bool)>>,
}

/// Only positive evidence of removal can retire a stored choice.
pub(super) fn refusal(model: Option<Model>, why: String) -> Refusal {
    let problem = if model == Some(Model::Missing) {
        Problem::Blocked
    } else {
        Problem::Busy
    };
    Refusal::new(problem, why)
}

pub(super) fn available(account: &Account) -> Payer {
    if account.kept.is_some() || account.asking == Some(true) {
        Payer::Uncertain
    } else if account.plugin.is_some() || (!account.available && account.limit.is_none()) {
        Payer::SignedOut
    } else if account.signed_in.is_none() && account.runs_as.is_none() {
        Payer::Uncertain
    } else {
        Payer::Same
    }
}

fn offered<'a>(list: &'a [OfferedModel], name: &str) -> Option<&'a OfferedModel> {
    list.iter()
        .find(|m| m.name == name)
        .or_else(|| list.iter().find(|m| m.stands_for.as_deref() == Some(name)))
}

pub(super) fn model_state(account: &Account, list: &[OfferedModel], name: &str) -> Model {
    let named = matches!(account.kind, AccountKind::Codex | AccountKind::Claude);
    let state = asks::evidence(list, name, named);
    if state == Model::Known
        && account.kind == AccountKind::Claude
        && account.billed != Billed::ByUse
        && !list.iter().any(|m| m.stands_for.as_deref() == Some(name))
        && !(name.starts_with("claude-")
            && name.bytes().any(|b| b.is_ascii_digit())
            && !name.contains("latest"))
    {
        return Model::Alias;
    }
    state
}

pub(super) fn resolve_start(
    step: Step<'_>,
    at: When,
    accounts: &[(Account, Vec<OfferedModel>)],
) -> Result<Resolved, Wait> {
    let name = step.name;
    let stop = |message: &str| Wait {
        why: if name.is_empty() {
            message.into()
        } else {
            format!("{name}. {message}")
        },
        model: None,
        attempted: None,
    };
    let choose = || stop("Choose an account.");
    let proposal = at == When::Propose;
    let (source, choice) = if let Some(agent) = step.own {
        ("step", Some(agent))
    } else if !proposal {
        return Err(choose());
    } else if let Some(task) = step.task {
        ("task", Some(task))
    } else {
        ("project", step.project)
    };
    let usual = choice.and_then(|a| {
        accounts
            .iter()
            .find(|(account, _)| a.account_id == account.id)
    });
    let suggestion = step.workflow.filter(|_| proposal && step.own.is_none());
    let (account, list) = if let Some(model) = suggestion {
        let mut candidates = accounts.iter().filter(|(account, list)| {
            available(account) == Payer::Same && offered(list, model).is_some()
        });
        if let Some(pair) = candidates
            .clone()
            .find(|(a, _)| usual.is_some_and(|(b, _)| a.id == b.id))
        {
            pair
        } else {
            let only = candidates.next().ok_or_else(choose)?;
            if candidates.next().is_some()
                || only.0.signed_in.is_none()
                || accounts.iter().any(|(a, _)| a.asking == Some(true))
            {
                return Err(choose());
            }
            only
        }
    } else {
        usual.ok_or_else(choose)?
    };
    let moment = match at {
        When::Approved(m) | When::Resume(m) | When::Legacy(m) => m,
        When::Propose | When::Confirm => Moment::Approve,
        When::Tap => Moment::Start,
    };
    // A task tap is checked against the warning again under the owner lock and
    // before launch. No earlier approval can carry that choice.
    if account.command_warning.is_some() && at != When::Tap {
        return Err(stop(
            account.why.as_deref().unwrap_or("Choose another tool."),
        ));
    }
    let mut payer = available(account);
    // A direct tap can use a confirmed login whose tool omits the team. It
    // supplies no evidence for an approval that can start later.
    if at == When::Tap
        && (account.available || account.command_warning.is_some())
        && account.kept.is_none()
        && account.asking != Some(true)
        && account.plugin.is_none()
        && (step.payer.flatten().is_none()
            || (account.command_warning.is_some() && account.signed_in.is_some()))
    {
        payer = Payer::Same;
    }
    if payer == Payer::Same
        && let Some(expected) = step.payer
        && expected != account.signed_in.as_deref()
    {
        payer = if account.signed_in.is_none() {
            Payer::Uncertain
        } else {
            Payer::Changed
        };
    }
    let mut asked = if let Some(model) = suggestion {
        Asks {
            model: Some(model.to_owned()),
            effort: None,
        }
    } else {
        choice.and_then(|a| a.asks.clone()).unwrap_or(Asks {
            model: None,
            effort: None,
        })
    };
    let named = asked.model.is_some();
    let continuing =
        !proposal && (!named || step.same) && step.conversation.is_some() && payer == Payer::Same;
    let recorded = continuing && step.conversation.flatten().is_some();
    let unknown = || {
        let choose = orchard_core::beforehand::choose_model(name);
        if named {
            format!("The last run did not record a full model name. {choose}")
        } else {
            choose
        }
    };
    if recorded {
        asked.model = step.conversation.flatten().map(str::to_owned);
    }
    if (step.same || continuing) && asked.model.is_none() {
        return Err(Wait {
            why: unknown(),
            model: Some(Model::Unreadable),
            attempted: None,
        });
    }
    if proposal {
        let found = match &asked.model {
            Some(model) => offered(list, model),
            None => list.iter().find(|one| one.is_default == Some(true)),
        };
        if let Some(m) = found {
            asked.model = Some(m.stands_for.as_ref().unwrap_or(&m.name).clone());
        }
    }
    let model = asked
        .model
        .as_deref()
        .map_or(Model::Known, |m| model_state(account, list, m));
    let model = match (at, model) {
        (_, Model::Unreadable) if recorded => Model::Known,
        (_, Model::Missing | Model::Alias) if continuing => {
            let why = match (model, named, asked.model.as_deref()) {
                (Model::Missing, true, Some(old)) => format!(
                    "{} no longer lists {old}. {}",
                    account.name,
                    orchard_core::beforehand::choose_model(name)
                ),
                _ => unknown(),
            };
            return Err(Wait {
                why,
                model: Some(Model::Unreadable),
                attempted: None,
            });
        }
        (_, Model::Unreadable) if continuing => Model::Unreadable,
        (When::Tap, _) => Model::Known,
        (When::Legacy(_), Model::Alias | Model::Unreadable) => Model::Legacy,
        _ => model,
    };
    let budget = spending(&account.name, show::spending(account.budget));
    let may_spend = budget.is_ok();
    let agent = Agent {
        account_id: account.id.clone(),
        asks: (asked.model.is_some() || asked.effort.is_some()).then(|| asked.clone()),
    };
    let attempted = || proposal.then(|| Box::new((agent.clone(), may_spend)));
    let decision = decide(moment, payer, model);
    let target = if matches!(decision, Decision::Refuse(_)) {
        asked.model.as_deref().unwrap_or(name)
    } else {
        name
    };
    if payer == Payer::SignedOut
        && !proposal
        && let Some(why) = &account.why
    {
        return Err(Wait {
            why: why.clone(),
            ..stop(why)
        });
    }
    if let Some(why) = decision.reason(moment, &account.name, target) {
        return Err(Wait {
            model: match decision {
                Decision::Refuse(m) => Some(m),
                _ => None,
            },
            attempted: attempted(),
            ..stop(&why)
        });
    }
    if let Some(why) = asks::misfit(list, &asks::asked(Some(&asked))) {
        return Err(Wait {
            attempted: attempted(),
            ..stop(&why)
        });
    }
    let wait = if step.paused && !matches!(at, When::Resume(_)) {
        Some(stop("Resume the project.").why)
    } else if step.limited && at != When::Tap {
        Some(stop(&format!("{} has reached its limit for now.", account.name)).why)
    } else if at == When::Tap || (moment == Moment::Answer && account.budget == Budget::NotSet) {
        None
    } else {
        budget.err().map(|why| stop(&why.message).why)
    };
    Ok(Resolved {
        agent,
        tool: account.kind,
        person: account.signed_in.clone(),
        pays: account.billed,
        same: step.same || recorded,
        recorded,
        source: if suggestion.is_some() {
            "workflow"
        } else {
            source
        },
        may_spend,
        wait,
    })
}

/// The step as approved. Neither a project edit nor another choice for the task
/// may supply anything here.
pub(super) struct Bound<'a> {
    pub phase: &'a str,
    pub account: &'a orchard_store::AccountView,
    pub asks: &'a orchard_store::Asks,
    pub person: Option<&'a str>,
    pub limited: bool,
    pub same: bool,
}

impl Orchard {
    /// Ask before spending the tap if this conversation cannot tell us its model.
    pub(super) async fn check_tap(
        &self,
        phase: &str,
        account: &orchard_store::AccountView,
        asks: &orchard_store::Asks,
        person: &Option<String>,
    ) -> Reply<()> {
        self.can_ask(account, asks, asks::For::Tap).await?;
        if matches!(
            account.kind,
            orchard_core::AccountKind::Codex | orchard_core::AccountKind::Claude
        ) {
            self.same_person(&account.id, person)?;
            let bound = Bound {
                phase,
                account,
                asks,
                person: person.as_deref(),
                limited: false,
                same: false,
            };
            self.resolve_bound(bound, When::Tap).await?;
        }
        Ok(())
    }

    /// Call outside the owner's turn. The tool may need a fresh look even for a prediction.
    pub(super) async fn resolve_bound(&self, bound: Bound<'_>, at: When) -> Reply<Resolved> {
        let (view, position) = self.phase_in_task(bound.phase).await?;
        let name = &view.summary.phases[position].name;
        let previous = view.phases[position].same_agent.as_ref();
        let recorded;
        let conversation = if let Some(last) = previous
            && (bound.asks.model.is_none()
                || last.model.is_none()
                || last.asked == bound.asks.model
                || last.model == bound.asks.model)
            && last.account == bound.account.id
            && last.person.is_some()
            && last.person == self.signed_in_now(bound.account).await?
        {
            if last.model.is_some() {
                Some(last.model.as_deref())
            } else {
                recorded = self.recorded_model(bound.phase, &last.account).await?;
                Some(recorded.as_deref())
            }
        } else {
            None
        };
        self.resolve_named(name, bound, at, false, conversation)
            .await
    }

    pub(super) async fn resolve_named(
        &self,
        name: &str,
        bound: Bound<'_>,
        at: When,
        paused: bool,
        conversation: Option<Option<&str>>,
    ) -> Reply<Resolved> {
        let id = &bound.account.id;
        let current = self.tools.show(bound.account, &[]);
        let mut asks = bound.asks.clone();
        if let Some(Some(recorded)) = conversation {
            asks.model = Some(recorded.to_owned());
        }
        let agent = Agent {
            account_id: id.clone(),
            asks: asks::shown(bound.asks),
        };
        let list = if asks == orchard_store::Asks::NOTHING
            || (at == When::Tap && conversation.is_none())
        {
            vec![]
        } else {
            let orchard = self.clone();
            let account = current.clone();
            blocking(move || {
                orchard
                    .tools
                    .models_for_a_start(&account.id, |models| {
                        asks::unlisted(&account, models, &asks)
                    })
                    .models
            })
            .await?
        };
        let held = Step {
            name,
            own: Some(&agent),
            payer: Some(bound.person),
            paused,
            limited: bound.limited,
            same: bound.same || conversation.is_some(),
            conversation,
            ..Step::default()
        };
        let decision = resolve_start(held, at, &[(current, list)])
            .map_err(|wait| refusal(wait.model, wait.why))?;
        if let Some(why) = &decision.wait {
            return Err(Refusal::new(Problem::Busy, why.clone()));
        }
        Ok(decision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchard::accounts::Tools;
    use orchard_core::{AccountKind as Kind, Budget as Spending};
    use orchard_store::AccountView;
    use std::path::Path;

    fn claude() -> (Account, Vec<OfferedModel>) {
        let dir = tempfile::tempdir().unwrap();
        let tools = Tools::of_demo(Path::new("/orchard"), dir.path());
        let mut account = tools.show(
            &AccountView {
                id: "reviewer".into(),
                name: "Claude Code".into(),
                kind: Kind::Claude,
                budget: Spending::NoLimit,
                balanced: false,
                by_use: None,
                plugin: None,
                limit: None,
                at_limit: None,
                keeps: None,
            },
            &[],
        );
        account.available = true;
        account.why = None;
        account.asking = None;
        account.signed_in = Some("first".into());
        account.runs_as = None;
        account.billed = Billed::Plan;
        (
            account,
            vec![OfferedModel {
                name: "opus".into(),
                title: None,
                stands_for: Some("claude-opus-5".into()),
                efforts: None,
                is_default: Some(true),
            }],
        )
    }

    #[test]
    fn a_command_warning_stops_even_an_old_approval_for_the_same_person() {
        let (mut account, list) = claude();
        account.available = false;
        account.command_warning = Some("this version".into());
        account.why = Some("Choose another tool.".into());
        let agent = Agent {
            account_id: account.id.clone(),
            asks: None,
        };
        let accounts = [(account, list)];
        let start = |at, who| {
            resolve_start(
                Step {
                    own: Some(&agent),
                    payer: Some(Some(who)),
                    ..Step::default()
                },
                at,
                &accounts,
            )
        };
        assert!(start(When::Tap, "first").is_ok());
        assert!(start(When::Tap, "other").is_err());
        for at in [
            When::Confirm,
            When::Legacy(Moment::Start),
            When::Approved(Moment::Start),
            When::Approved(Moment::Retry),
            When::Resume(Moment::Start),
        ] {
            assert_eq!(start(at, "first").unwrap_err().why, "Choose another tool.");
        }
    }

    #[test]
    fn an_old_approval_hits_the_command_warning_before_a_missing_model() {
        let (mut account, list) = claude();
        account.available = false;
        account.command_warning = Some("this version".into());
        account.why = Some("Choose another tool.".into());
        let agent = Agent {
            account_id: account.id.clone(),
            asks: None,
        };
        let step = Step {
            name: "Build",
            own: Some(&agent),
            payer: Some(Some("first")),
            same: true,
            conversation: Some(None),
            ..Step::default()
        };
        let wait =
            resolve_start(step, When::Legacy(Moment::Start), &[(account, list)]).unwrap_err();
        assert_eq!(wait.why, "Build. Choose another tool.");
        assert_eq!(wait.model, None);
    }

    #[test]
    fn the_host_names_the_same_wait_as_the_page() {
        let original = claude();
        for moment in [
            Moment::Approve,
            Moment::Start,
            Moment::Retry,
            Moment::Answer,
        ] {
            for who in ["in", "out", "unknown", "other", "removed"] {
                for model in ["known", "short", "unreadable", "missing", "old"] {
                    let (mut account, mut list) = original.clone();
                    match who {
                        "out" => account.available = false,
                        "unknown" => account.asking = Some(true),
                        "other" => account.signed_in = Some("second".into()),
                        _ => {}
                    }
                    let requested = match model {
                        "short" | "old" => "opus",
                        "missing" => "claude-opus-4",
                        _ => "claude-opus-5",
                    };
                    if model == "unreadable" {
                        list.clear();
                    }
                    let choice = Agent {
                        account_id: account.id.clone(),
                        asks: Some(Asks {
                            model: Some(requested.into()),
                            effort: None,
                        }),
                    };
                    let accounts = if who == "removed" {
                        vec![]
                    } else {
                        vec![(account, list)]
                    };
                    let check = |when, paused| {
                        resolve_start(
                            Step {
                                name: "Build",
                                own: Some(&choice),
                                payer: Some(Some("first")),
                                paused,
                                ..Step::default()
                            },
                            when,
                            &accounts,
                        )
                    };
                    let old = model == "old" && moment != Moment::Approve;
                    let (preview, launch) = if old {
                        (When::Legacy(moment), When::Legacy(moment))
                    } else if moment == Moment::Approve {
                        (When::Confirm, When::Confirm)
                    } else {
                        (When::Resume(moment), When::Approved(moment))
                    };
                    let prediction = check(preview, matches!(preview, When::Resume(_)));
                    let start = check(launch, false);
                    assert_eq!(prediction, start, "{moment:?} {who} {model}");
                    assert_eq!(start.is_ok(), who == "in" && (old || model == "known"));
                    if let Err(wait) = start {
                        assert!(wait.why.contains("Build"), "{wait:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_a_readable_list_can_rule_out_a_model_at_any_start() {
        for billed in [Billed::Plan, Billed::ByUse] {
            let (mut account, offered) = claude();
            account.billed = billed;
            let mut gone = offered.clone();
            gone[0].stands_for = Some("claude-opus-6".into());
            for (list, problem) in [
                (offered, None),
                (gone, Some(Problem::Blocked)),
                (vec![], Some(Problem::Busy)),
            ] {
                let asks = orchard_store::Asks {
                    model: Some("claude-opus-5".into()),
                    effort: None,
                };
                let agent = Agent {
                    account_id: account.id.clone(),
                    asks: asks::shown(&asks),
                };
                let accounts = [(account.clone(), list.clone())];
                for start in ["step", "Lead", "log reader", "limit choice"] {
                    let stopped = match start {
                        "Lead" | "log reader" => asks::model_issue(&account, &list, &asks),
                        _ => resolve_start(
                            Step {
                                name: "Build",
                                own: Some(&agent),
                                ..Step::default()
                            },
                            When::Approved(Moment::Start),
                            &accounts,
                        )
                        .err()
                        .map(|w| refusal(w.model, w.why)),
                    };
                    assert_eq!(
                        stopped.as_ref().map(|why| &why.error),
                        problem.as_ref(),
                        "{start} {billed:?}"
                    );
                    if let Some(why) = stopped {
                        assert_eq!(
                            why.message.contains("cannot read"),
                            problem == Some(Problem::Busy),
                            "{start}: {}",
                            why.message
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_listed_short_name_is_not_exact_even_when_paid_by_use() {
        let (mut account, list) = claude();
        account.billed = Billed::ByUse;
        assert_eq!(model_state(&account, &list, "opus"), Model::Alias);
        assert_eq!(model_state(&account, &list, "claude-opus-5"), Model::Known);
    }

    #[test]
    fn an_unrecorded_model_needs_a_listed_choice_on_every_start() {
        let (account, list) = claude();
        for at in [
            When::Approved(Moment::Start),
            When::Tap,
            When::Approved(Moment::Answer),
            When::Resume(Moment::Start),
            When::Approved(Moment::Retry),
            When::Legacy(Moment::Retry),
        ] {
            for name in [
                Some("claude-opus-5"),
                None,
                Some("claude-opus-4"),
                Some("opus"),
            ] {
                let agent = Agent {
                    account_id: account.id.clone(),
                    asks: name.map(|m| Asks {
                        model: Some(m.into()),
                        effort: None,
                    }),
                };
                let go = |offers| {
                    resolve_start(
                        Step {
                            name: "Build",
                            own: Some(&agent),
                            same: true,
                            conversation: Some(None),
                            ..Step::default()
                        },
                        at,
                        &[(account.clone(), offers)],
                    )
                };
                assert!(go(vec![]).is_err(), "{at:?} {name:?}");
                let result = go(list.clone());
                if name == Some("claude-opus-5") {
                    let decision = result.unwrap();
                    assert_eq!(decision.agent, agent);
                    assert!(!decision.recorded);
                } else {
                    let wait = result.unwrap_err();
                    assert!(
                        wait.why.contains("Choose a model for Build"),
                        "{at:?} {wait:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_recorded_model_counts_even_after_the_short_name_moves() {
        let (account, mut list) = claude();
        let agent = Agent {
            account_id: account.id.clone(),
            asks: Some(Asks {
                model: Some("opus".into()),
                effort: None,
            }),
        };
        let go = |models: &[OfferedModel], recorded, at| {
            resolve_start(
                Step {
                    name: "Build",
                    own: Some(&agent),
                    same: true,
                    conversation: Some(recorded),
                    ..Step::default()
                },
                at,
                &[(account.clone(), models.to_vec())],
            )
        };
        let old = Some("claude-opus-5");
        let mut new = list[0].clone();
        new.stands_for = Some("claude-opus-6".into());
        list[0].name = "claude-opus-5".into();
        list[0].stands_for = None;
        list.push(new);
        for at in [
            When::Tap,
            When::Legacy(Moment::Retry),
            When::Approved(Moment::Answer),
            When::Resume(Moment::Start),
        ] {
            for offered in [&list[..], &[]] {
                let kept = go(offered, old, at).unwrap();
                assert_eq!(kept.agent.asks.unwrap().model.as_deref(), old);
            }
            assert!(
                go(&list, None, at)
                    .unwrap_err()
                    .why
                    .contains("did not record")
            );
            assert!(
                go(&list[1..], old, at)
                    .unwrap_err()
                    .why
                    .contains("no longer lists claude-opus-5")
            );
        }
    }

    #[test]
    fn only_the_same_conversation_can_attest_its_model_without_a_list() {
        let (account, mut list) = claude();
        let old = "claude-opus-5";
        let mut choice = Agent {
            account_id: account.id.clone(),
            asks: None,
        };
        for moment in [Moment::Start, Moment::Retry, Moment::Answer] {
            for picked in [false, true] {
                choice.asks = picked.then(|| Asks {
                    model: Some(old.into()),
                    effort: None,
                });
                for kept in [false, true] {
                    for shows in ["known", "unreadable", "removed"] {
                        list[0].stands_for = Some(
                            if shows == "removed" {
                                "claude-opus-6"
                            } else {
                                old
                            }
                            .into(),
                        );
                        let offers = if shows == "unreadable" {
                            vec![]
                        } else {
                            list.clone()
                        };
                        let accounts = [(account.clone(), offers)];
                        let resolve = |when, payer| {
                            resolve_start(
                                Step {
                                    name: "Build",
                                    own: Some(&choice),
                                    payer: Some(Some(payer)),
                                    conversation: kept.then_some(Some(old)),
                                    ..Step::default()
                                },
                                when,
                                &accounts,
                            )
                        };
                        let result = resolve(When::Approved(moment), "first");
                        assert_eq!(result, resolve(When::Resume(moment), "first"));
                        assert!(resolve(When::Approved(moment), "other").is_err());
                        if picked && shows != "known" {
                            assert!(result.is_err());
                        } else if !picked && kept && shows == "removed" {
                            assert_eq!(result.unwrap_err().why, "Choose a model for Build.");
                        } else {
                            let outcome = result.unwrap();
                            assert_eq!(outcome.recorded, !picked && kept);
                            assert_eq!(
                                outcome.agent.asks.and_then(|a| a.model).as_deref(),
                                (picked || kept).then_some(old)
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_prediction_and_a_start_use_the_same_evidence() {
        let original = claude();
        let chosen = Agent {
            account_id: original.0.id.clone(),
            asks: Some(Asks {
                model: Some("opus".into()),
                effort: Some("high".into()),
            }),
        };
        let view = std::slice::from_ref(&original);
        let default = Agent {
            account_id: "removed".into(),
            asks: None,
        };
        let allowed = resolve_start(
            Step {
                name: "Review",
                own: Some(&chosen),
                task: Some(&default),
                ..Step::default()
            },
            When::Propose,
            view,
        )
        .unwrap();
        assert_eq!(
            allowed.agent.asks.as_ref().unwrap().model.as_deref(),
            Some("claude-opus-5")
        );
        assert_eq!(
            allowed.agent.asks.as_ref().unwrap().effort.as_deref(),
            Some("high")
        );
        let unresolved = Agent {
            asks: None,
            ..chosen.clone()
        };
        for moment in [Moment::Start, Moment::Retry, Moment::Answer] {
            for case in [
                "ready",
                "removed",
                "out",
                "changed",
                "uncertain",
                "missing",
                "unreadable",
                "empty",
                "moved",
                "limit",
                "paused",
                "same",
            ] {
                let mut all = vec![original.clone()];
                match case {
                    "removed" => all.clear(),
                    "out" => all[0].0.available = false,
                    "changed" => all[0].0.signed_in = Some("second".into()),
                    "uncertain" => all[0].0.asking = Some(true),
                    "missing" => all[0].1[0].name = "other".into(),
                    "unreadable" | "empty" => all[0].1.clear(),
                    "moved" => all[0].1[0].stands_for = Some("claude-opus-6".into()),
                    _ => {}
                }
                if case == "missing" {
                    all[0].1[0].stands_for = None;
                }
                let run = |at, paused| {
                    resolve_start(
                        Step {
                            name: "Review",
                            own: Some(if case == "same" {
                                &unresolved
                            } else {
                                &allowed.agent
                            }),
                            task: Some(&default),
                            project: Some(&default),
                            payer: Some(allowed.person.as_deref()),
                            same: case == "same",
                            paused,
                            limited: case == "limit",
                            ..Step::default()
                        },
                        at,
                        &all,
                    )
                };
                let preview = run(When::Resume(moment), true);
                let launch = run(When::Approved(moment), false);
                assert_eq!(preview, launch, "{moment:?} {case}");
                let reason = match &launch {
                    Ok(choice) => choice.wait.as_deref(),
                    Err(why) => Some(why.why.as_str()),
                };
                assert_eq!(
                    reason.is_none(),
                    matches!(case, "ready" | "paused"),
                    "{case}: {launch:?}"
                );
                if let Some(reason) = reason {
                    assert!(reason.contains("Review"), "{reason}");
                }
                if case == "paused" {
                    assert!(run(When::Approved(moment), true).unwrap().wait.is_some());
                }
            }
        }
        let mut moving = original;
        moving.1[0].stands_for = None;
        let one = &[moving];
        let chosen = Step {
            name: "Review",
            own: Some(&chosen),
            ..Step::default()
        };
        assert_eq!(
            resolve_start(chosen, When::Propose, one).unwrap_err().model,
            Some(Model::Alias)
        );
        let choice = Step {
            name: "Review",
            own: Some(&unresolved),
            same: true,
            ..Step::default()
        };
        assert_eq!(
            resolve_start(choice, When::Propose, one).unwrap_err().why,
            "Choose a model for Review."
        );
    }
}
