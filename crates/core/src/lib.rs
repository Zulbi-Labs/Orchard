pub mod accept;
pub mod artifact;
pub mod beforehand;
pub mod behind;
mod block;
#[cfg(test)]
mod cases;
pub mod comment;
pub mod delivery;
pub mod document;
pub mod effective;
pub mod flag_end;
pub mod handoff;
pub mod identity;
pub mod initiative;
pub mod lead;
pub mod limit;
pub mod line;
pub mod loose_words;
pub mod may_create;
pub mod merging;
pub mod moment;
pub mod needs_person;
pub mod own_work;
pub mod pace;
pub mod phase;
pub mod point;
pub mod priority;
pub mod project_limits;
pub mod question;
#[cfg(test)]
mod random;
pub mod request;
pub mod request_checks;
pub mod resume;
pub mod review;
pub mod review_requests;
pub mod rollout;
pub mod room;
mod run_for;
pub mod same_agent;
pub mod stack;
pub mod touched;
pub mod tries;
pub mod wait;

pub use run_for::RunFor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subscription {
    Claude,
    ChatGpt,
    Google,
}

impl Subscription {
    /// See decision 003 for the terms.
    fn may_start_itself(self) -> bool {
        match self {
            Self::Claude => false,
            Self::ChatGpt | Self::Google => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecutionRoute {
    PersonalSubscription(Subscription),
    Managed { allow_automatic: bool },
}

impl ExecutionRoute {
    pub fn keeps_what_it_reads(self) -> bool {
        self == Self::PersonalSubscription(Subscription::Google)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountKind {
    /// For tests and the demo. Nobody pays for it.
    StandIn,
    Codex,
    Antigravity,
    Claude,
}

impl AccountKind {
    pub fn route(self) -> ExecutionRoute {
        match self {
            Self::StandIn => ExecutionRoute::Managed {
                allow_automatic: true,
            },
            Self::Codex => ExecutionRoute::PersonalSubscription(Subscription::ChatGpt),
            Self::Antigravity => ExecutionRoute::PersonalSubscription(Subscription::Google),
            Self::Claude => ExecutionRoute::PersonalSubscription(Subscription::Claude),
        }
    }

    /// Follows the terms for keys and not those for plans, see decision 003. The others know no
    /// such account.
    pub fn route_by_use(self) -> ExecutionRoute {
        match self {
            Self::Codex | Self::Claude => ExecutionRoute::Managed {
                allow_automatic: false,
            },
            Self::StandIn | Self::Antigravity => self.route(),
        }
    }

    /// An approval beforehand then needs that, see decision 003.
    pub fn says_who(self) -> bool {
        match self {
            Self::Claude => true,
            Self::StandIn | Self::Codex | Self::Antigravity => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    OwnerRequest,
    SharedJob,
    ExternalMessage,
    FollowUp,
    Replacement,
    /// By someone the owner chose.
    ChosenComment,
    /// Reading a review starts a new worker, even if its author was chosen.
    ReviewRequest,
    LeadQuestion,
    /// Before a step of a flag, as the owner approved it. It comes days later and more than once, so it
    /// is no [`Self::ApprovedStart`].
    LogsBeforeStep,
    /// The news came that an agent ended its run to wait for. See [`artifact`].
    Awaited,
    /// The last run ended at a usage limit, and the owner chose for its account what follows. See
    /// [`limit`].
    AfterLimit,
    /// See [`beforehand`].
    ApprovedStart,
    /// The owner answered the question that the last run ended with, and let the phase go on with
    /// the same tap.
    Answered,
    /// The owner ended the last run a moment ago, so that the same agent goes on with their words. See
    /// decision 003. Whatever they say after that tap ends its right, also that starts need a person.
    Interrupted,
}

impl Trigger {
    /// Words that go to a worker who is there start nobody.
    fn starts_by_itself(self) -> bool {
        !matches!(
            self,
            Self::OwnerRequest | Self::ChosenComment | Self::Interrupted
        )
    }
}

/// See decision 003.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Nobody paused the project, or the owner chose this task to go on meanwhile.
    Runs,
    Paused,
    /// Whatever the pause says, the owner keeps starting an agent for a person here. See
    /// [`needs_person`].
    NeedsPerson,
}

/// From strictest to loosest, so the smaller of two answers is the one that holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Disposition {
    Block,
    Inbox,
    EligibleForDispatch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Budget {
    /// The owner can still start work, but nothing starts by itself.
    NotSet,
    NoLimit,
    Left,
    Spent,
}

#[derive(Clone, Copy, Debug)]
pub struct RoutePolicy {
    pub route: ExecutionRoute,
    pub source_allowed: bool,
    pub provider_allowed: bool,
    pub data_allowed: bool,
    pub grant_active: bool,
    pub budget: Budget,
    /// False means Ask me.
    pub balanced: bool,
}

impl RoutePolicy {
    /// The one answer to "may this start now".
    pub fn evaluate(self, trigger: Trigger, pace: Pace) -> Disposition {
        let answer = self.whatever_the_pace(trigger);
        match pace {
            Pace::Paused if trigger != Trigger::OwnerRequest => answer.min(Disposition::Inbox),
            Pace::NeedsPerson if trigger.starts_by_itself() => answer.min(Disposition::Inbox),
            Pace::Paused | Pace::NeedsPerson | Pace::Runs => answer,
        }
    }

    fn whatever_the_pace(self, trigger: Trigger) -> Disposition {
        if !(self.source_allowed
            && self.provider_allowed
            && self.data_allowed
            && self.grant_active
            && self.budget != Budget::Spent)
        {
            return Disposition::Block;
        }

        // Its tool keeps every conversation, and cannot work without its own tools. See decision 020.
        if matches!(trigger, Trigger::LogsBeforeStep | Trigger::ReviewRequest)
            && self.route.keeps_what_it_reads()
        {
            return Disposition::Block;
        }

        let may_start_itself = match self.route {
            ExecutionRoute::PersonalSubscription(plan) => plan.may_start_itself(),
            ExecutionRoute::Managed { .. } => true,
        };
        match (self.route, trigger) {
            (ExecutionRoute::PersonalSubscription(_), Trigger::SharedJob) => Disposition::Block,
            (_, trigger)
                if self.budget == Budget::NotSet
                    && !matches!(
                        trigger,
                        Trigger::OwnerRequest | Trigger::Answered | Trigger::Interrupted
                    ) =>
            {
                Disposition::Inbox
            }
            // Money for each word, and the page of such an account does not say yet that this can
            // happen. See decision 003.
            (
                ExecutionRoute::Managed {
                    allow_automatic: false,
                },
                Trigger::Awaited | Trigger::ReviewRequest,
            ) => Disposition::Inbox,
            // Ask me means ask, even where other automatic work is allowed.
            (
                _,
                Trigger::Replacement
                | Trigger::ChosenComment
                | Trigger::LeadQuestion
                | Trigger::LogsBeforeStep
                | Trigger::ReviewRequest
                | Trigger::Awaited
                | Trigger::AfterLimit,
            ) if !(self.balanced && may_start_itself) => Disposition::Inbox,
            // The first four are the owner's own request, only the last two are from before. So Ask
            // me does not count for them, and a Claude plan takes them as well.
            (
                _,
                Trigger::OwnerRequest
                | Trigger::ApprovedStart
                | Trigger::Answered
                | Trigger::Interrupted
                | Trigger::Replacement
                | Trigger::ChosenComment
                | Trigger::LeadQuestion
                | Trigger::LogsBeforeStep
                | Trigger::ReviewRequest
                | Trigger::Awaited
                | Trigger::AfterLimit,
            )
            | (
                ExecutionRoute::Managed {
                    allow_automatic: true,
                },
                _,
            ) => Disposition::EligibleForDispatch,
            _ => Disposition::Inbox,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(route: ExecutionRoute) -> RoutePolicy {
        RoutePolicy {
            route,
            source_allowed: true,
            provider_allowed: true,
            data_allowed: true,
            grant_active: true,
            budget: Budget::Left,
            balanced: true,
        }
    }

    const PLANS: [Subscription; 3] = [
        Subscription::Claude,
        Subscription::ChatGpt,
        Subscription::Google,
    ];

    #[test]
    fn a_review_needs_a_new_automatic_start_on_a_route_that_can_read_in_isolation() {
        use Disposition::*;
        use ExecutionRoute::*;
        use Subscription::*;
        for (route, expected) in [
            (PersonalSubscription(Claude), Inbox),
            (PersonalSubscription(Google), Block),
            (PersonalSubscription(ChatGpt), EligibleForDispatch),
            (
                Managed {
                    allow_automatic: false,
                },
                Inbox,
            ),
            (
                Managed {
                    allow_automatic: true,
                },
                EligibleForDispatch,
            ),
        ] {
            let policy = allowed(route);
            let review = |policy: RoutePolicy| policy.evaluate(Trigger::ReviewRequest, Pace::Runs);
            assert_eq!(review(policy), expected);
            assert_ne!(
                review(RoutePolicy {
                    balanced: false,
                    ..policy
                }),
                EligibleForDispatch
            );
            for budget in [Budget::Spent, Budget::NotSet] {
                assert_ne!(
                    review(RoutePolicy { budget, ..policy }),
                    EligibleForDispatch
                );
            }
        }
    }

    #[test]
    fn only_a_claude_plan_can_never_start_work_by_itself() {
        let asks = |route, balanced| {
            let policy = RoutePolicy {
                balanced,
                ..allowed(route)
            };
            let answers = [
                Trigger::Replacement,
                Trigger::ChosenComment,
                Trigger::LeadQuestion,
                Trigger::AfterLimit,
            ]
            .map(|t| policy.evaluate(t, Pace::Runs));
            assert_eq!(answers, [answers[0]; 4], "one setting covers them all");
            let logs = match route {
                ExecutionRoute::PersonalSubscription(Subscription::Google) => Disposition::Block,
                _ => answers[0],
            };
            let reads = policy.evaluate(Trigger::LogsBeforeStep, Pace::Runs);
            assert_eq!(reads, logs, "it would keep the log");
            let on_a_plan = matches!(route, ExecutionRoute::PersonalSubscription(_));
            if on_a_plan {
                assert_eq!(policy.evaluate(Trigger::Awaited, Pace::Runs), answers[0]);
            }
            answers[0] == Disposition::Inbox
        };
        for plan in PLANS {
            let route = ExecutionRoute::PersonalSubscription(plan);
            assert_eq!(asks(route, true), plan == Subscription::Claude, "{plan:?}");
            assert!(asks(route, false), "{plan:?}");
        }
        for allow_automatic in [true, false] {
            let key = ExecutionRoute::Managed { allow_automatic };
            assert!(!asks(key, true));
            assert!(asks(key, false), "Ask me also covers an API key");
        }
    }

    #[test]
    fn what_the_owner_approved_starts_everywhere_but_not_without_a_budget() {
        let on = |route, budget, trigger| {
            let policy = RoutePolicy {
                balanced: false,
                budget,
                ..allowed(route)
            };
            policy.evaluate(trigger, Pace::Runs)
        };
        let plans = PLANS.map(ExecutionRoute::PersonalSubscription);
        for route in plans {
            for trigger in [
                Trigger::ApprovedStart,
                Trigger::Answered,
                Trigger::Interrupted,
            ] {
                let yes = Disposition::EligibleForDispatch;
                assert_eq!(on(route, Budget::Left, trigger), yes, "{route:?}");
                assert_eq!(on(route, Budget::Spent, trigger), Disposition::Block);
            }
            let without = |trigger| on(route, Budget::NotSet, trigger);
            assert_eq!(without(Trigger::ApprovedStart), Disposition::Inbox);
            // One run that they asked for a moment ago, as with a tap on Continue.
            let answered = without(Trigger::Answered);
            assert_eq!(answered, Disposition::EligibleForDispatch);
        }
    }

    #[test]
    fn where_it_is_paused_or_needs_a_person_only_the_owner_starts_anything() {
        let everything = [
            Trigger::OwnerRequest,
            Trigger::SharedJob,
            Trigger::ExternalMessage,
            Trigger::FollowUp,
            Trigger::Replacement,
            Trigger::ChosenComment,
            Trigger::LeadQuestion,
            Trigger::LogsBeforeStep,
            Trigger::ReviewRequest,
            Trigger::Awaited,
            Trigger::AfterLimit,
            Trigger::ApprovedStart,
            Trigger::Answered,
            Trigger::Interrupted,
        ];
        let routes = [
            ExecutionRoute::PersonalSubscription(Subscription::Claude),
            ExecutionRoute::PersonalSubscription(Subscription::ChatGpt),
            ExecutionRoute::Managed {
                allow_automatic: true,
            },
            AccountKind::Claude.route_by_use(),
        ];
        for route in routes {
            for budget in [Budget::Left, Budget::Spent] {
                let policy = RoutePolicy {
                    budget,
                    ..allowed(route)
                };
                for trigger in everything {
                    let before = policy.evaluate(trigger, Pace::Runs);
                    let expected = match trigger {
                        Trigger::OwnerRequest => before,
                        _ => before.min(Disposition::Inbox),
                    };
                    let paused = policy.evaluate(trigger, Pace::Paused);
                    assert_eq!(paused, expected, "{route:?} {budget:?} {trigger:?}");
                    let expected = match trigger {
                        Trigger::ChosenComment | Trigger::Interrupted => before,
                        _ => expected,
                    };
                    let kept = policy.evaluate(trigger, Pace::NeedsPerson);
                    assert_eq!(kept, expected, "{route:?} {budget:?} {trigger:?}");
                }
            }
        }
    }

    #[test]
    fn paid_by_use_follows_the_owner_and_not_the_plan_of_the_tool() {
        use Trigger::*;
        for kind in [AccountKind::Codex, AccountKind::Claude] {
            let on = |budget, balanced, trigger| {
                let policy = RoutePolicy {
                    budget,
                    balanced,
                    ..allowed(kind.route_by_use())
                };
                policy.evaluate(trigger, Pace::Runs)
            };
            for trigger in [Replacement, ChosenComment, LeadQuestion, AfterLimit] {
                let starts = |budget, balanced| on(budget, balanced, trigger);
                let yes = Disposition::EligibleForDispatch;
                assert_eq!(starts(Budget::NoLimit, true), yes, "{trigger:?}");
                assert_eq!(starts(Budget::NoLimit, false), Disposition::Inbox);
                assert_eq!(starts(Budget::NotSet, true), Disposition::Inbox);
            }
            for trigger in [SharedJob, ExternalMessage, FollowUp, Awaited] {
                let answer = on(Budget::NoLimit, true, trigger);
                assert_eq!(answer, Disposition::Inbox, "{trigger:?}");
            }
            for trigger in [OwnerRequest, ApprovedStart, Answered] {
                let answer = on(Budget::NoLimit, false, trigger);
                assert_eq!(answer, Disposition::EligibleForDispatch, "{trigger:?}");
            }
        }
        for kind in [AccountKind::StandIn, AccountKind::Antigravity] {
            assert_eq!(kind.route_by_use(), kind.route());
        }
    }

    #[test]
    fn each_tool_runs_on_the_plan_that_pays_for_it() {
        let starts = |kind: AccountKind| {
            allowed(kind.route()).evaluate(Trigger::LeadQuestion, Pace::Runs)
                == Disposition::EligibleForDispatch
        };
        use AccountKind::{Antigravity, Claude, Codex, StandIn};
        assert_eq!(
            [StandIn, Codex, Antigravity, Claude].map(starts),
            [true, true, true, false]
        );
        let plan = ExecutionRoute::PersonalSubscription;
        assert_eq!(Codex.route(), plan(Subscription::ChatGpt));
        assert_eq!(Antigravity.route(), plan(Subscription::Google));
    }

    #[test]
    fn nothing_starts_itself_until_the_owner_decides_on_a_budget() {
        let route = ExecutionRoute::Managed {
            allow_automatic: true,
        };
        for (budget, expected) in [
            (Budget::NotSet, Disposition::Inbox),
            (Budget::NoLimit, Disposition::EligibleForDispatch),
            (Budget::Left, Disposition::EligibleForDispatch),
            (Budget::Spent, Disposition::Block),
        ] {
            let policy = RoutePolicy {
                budget,
                ..allowed(route)
            };
            for trigger in [
                Trigger::SharedJob,
                Trigger::ExternalMessage,
                Trigger::FollowUp,
                Trigger::Replacement,
                Trigger::ChosenComment,
                Trigger::LeadQuestion,
            ] {
                assert_eq!(
                    policy.evaluate(trigger, Pace::Runs),
                    expected,
                    "{budget:?} {trigger:?}"
                );
            }
            let by_owner = match budget {
                Budget::Spent => Disposition::Block,
                _ => Disposition::EligibleForDispatch,
            };
            assert_eq!(
                policy.evaluate(Trigger::OwnerRequest, Pace::Runs),
                by_owner,
                "{budget:?}"
            );
        }
        let claude = RoutePolicy {
            budget: Budget::NoLimit,
            ..allowed(ExecutionRoute::PersonalSubscription(Subscription::Claude))
        };
        let answer = claude.evaluate(Trigger::ChosenComment, Pace::Runs);
        assert_eq!(
            answer,
            Disposition::Inbox,
            "no limit does not unlock Claude"
        );
    }

    #[test]
    fn personal_inbox_never_dispatches_incoming_or_chained_requests() {
        for plan in PLANS {
            let personal = allowed(ExecutionRoute::PersonalSubscription(plan));
            for (trigger, expected) in [
                (Trigger::ExternalMessage, Disposition::Inbox),
                (Trigger::FollowUp, Disposition::Inbox),
                (Trigger::OwnerRequest, Disposition::EligibleForDispatch),
                (Trigger::SharedJob, Disposition::Block),
            ] {
                assert_eq!(
                    personal.evaluate(trigger, Pace::Runs),
                    expected,
                    "{plan:?} {trigger:?}"
                );
            }
        }
    }

    #[test]
    fn managed_execution_is_opt_in() {
        for (allow_automatic, expected) in [
            (true, Disposition::EligibleForDispatch),
            (false, Disposition::Inbox),
        ] {
            let policy = allowed(ExecutionRoute::Managed { allow_automatic });
            assert_eq!(
                policy.evaluate(Trigger::ExternalMessage, Pace::Runs),
                expected
            );
            assert_eq!(policy.evaluate(Trigger::SharedJob, Pace::Runs), expected);
            assert_eq!(policy.evaluate(Trigger::FollowUp, Pace::Runs), expected);
            assert_eq!(
                policy.evaluate(Trigger::OwnerRequest, Pace::Runs),
                Disposition::EligibleForDispatch
            );
        }
    }

    #[test]
    fn neither_a_click_nor_automation_can_override_a_denial() {
        for route in [
            ExecutionRoute::PersonalSubscription(Subscription::ChatGpt),
            ExecutionRoute::Managed {
                allow_automatic: false,
            },
            ExecutionRoute::Managed {
                allow_automatic: true,
            },
        ] {
            let yes = allowed(route);
            for policy in [
                RoutePolicy {
                    source_allowed: false,
                    ..yes
                },
                RoutePolicy {
                    provider_allowed: false,
                    ..yes
                },
                RoutePolicy {
                    data_allowed: false,
                    ..yes
                },
                RoutePolicy {
                    grant_active: false,
                    ..yes
                },
                RoutePolicy {
                    budget: Budget::Spent,
                    ..yes
                },
            ] {
                for trigger in [
                    Trigger::SharedJob,
                    Trigger::ExternalMessage,
                    Trigger::OwnerRequest,
                    Trigger::FollowUp,
                    Trigger::Replacement,
                    Trigger::ChosenComment,
                    Trigger::LeadQuestion,
                ] {
                    assert_eq!(policy.evaluate(trigger, Pace::Runs), Disposition::Block);
                }
            }
        }
    }
}
