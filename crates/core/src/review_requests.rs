// Decides: rights, start
//! An answer travels back to the conversation that prompted it. The builder reads before
//! anything can be reopened. Its own opinion can never make another change eligible.

/// How often a conversation may go back and forth before a person takes over.
pub const MOST: i64 = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Opinion {
    Question,
    Disagree,
    Inside,
    Outside,
    Unsure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Owner {
    NoStart,
    NoAnswer,
    Wider,
    Unsure,
    Repair,
    Again,
    Rounds,
    Starts,
    Interrupted,
    UncertainSend,
    Tries,
    BudgetSpent,
    BudgetMissing,
    AnotherRepair,
    CheckRepair,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Next {
    Quiet,
    Wait,
    Evaluate,
    Repair,
    Reply,
    Ask(Owner),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Progress {
    New,
    Evaluating,
    Interrupted,
    Read(Opinion),
    /// Freshly accepted work on the same draft, still answering the same request.
    Repaired,
    UnconfirmedRepair,
    Sending,
    Unknown,
    Answered,
    Referred,
}

/// Repeated before asking the program to send, even when the agent finished before a pause.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Standing {
    /// A live task with the same accepted result and the open draft that it created.
    pub own: bool,
    /// Same publication, link, thread, visible request and reviewed commit, with the line still open.
    pub current: bool,
    /// A person the owner chose, still verified by the service as able to write.
    pub chosen: bool,
    /// Pause, hold, unread source, quiet period, checks not in yet, or other work in progress.
    pub wait: bool,
    /// Each right is for this task, publication, builder and draft.
    pub evaluate: bool,
    pub reply: bool,
    pub repair: bool,
    pub tries_left: i64,
    pub budget: crate::Budget,
    /// Reservation of a merge wins until its outcome is known.
    pub merging: bool,
    /// The approval bounds all starts across threads, even if an evaluation never answers.
    pub starts_left: i64,
    pub rounds: i64,
    pub answered: i64,
    pub disagreed: bool,
    pub progress: Progress,
}

impl Owner {
    pub fn waiting(self) -> Option<&'static str> {
        match self {
            Self::Tries => Some("tries"),
            Self::BudgetSpent => Some("spent"),
            Self::BudgetMissing => Some("not_set"),
            _ => None,
        }
    }
}

pub fn next(now: Standing) -> Next {
    use Next::*;
    use Progress::*;

    if !now.own || !now.current || !now.chosen || !now.evaluate {
        return Quiet;
    }
    if matches!(now.progress, Referred) {
        return Quiet;
    }
    if now.wait || matches!(now.progress, Evaluating | Sending) {
        return Wait;
    }
    if now.progress == Unknown {
        return Ask(Owner::UncertainSend);
    }
    if !(1..=MOST).contains(&now.rounds) || !(0..now.rounds).contains(&now.answered) {
        return Ask(Owner::Rounds);
    }
    match now.progress {
        New if now.starts_left <= 0 => Ask(Owner::Starts),
        New => Evaluate,
        Read(Opinion::Outside) => Ask(Owner::Wider),
        Read(Opinion::Unsure) => Ask(Owner::Unsure),
        Read(Opinion::Inside) if !now.repair => Ask(Owner::Repair),
        Read(Opinion::Inside) if now.merging => Wait,
        Read(Opinion::Inside) if now.budget == crate::Budget::Spent => Ask(Owner::BudgetSpent),
        Read(Opinion::Inside) if now.budget == crate::Budget::NotSet => Ask(Owner::BudgetMissing),
        Read(Opinion::Inside) if now.tries_left <= 0 => Ask(Owner::Tries),
        Read(Opinion::Inside) => Repair,
        Repaired | UnconfirmedRepair if !now.repair => Quiet,
        UnconfirmedRepair => Ask(Owner::CheckRepair),
        Repaired if !now.reply => Ask(Owner::NoAnswer),
        Repaired => Reply,
        Read(Opinion::Disagree) if now.disagreed => Ask(Owner::Again),
        Read(_) if !now.reply => Ask(Owner::NoAnswer),
        Read(_) => Reply,
        Interrupted => Ask(Owner::Interrupted),
        Answered | Referred => Quiet,
        Evaluating | Sending | Unknown => Wait,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Next::*;
    use Progress::*;

    const NEW: Standing = Standing {
        own: true,
        current: true,
        chosen: true,
        wait: false,
        evaluate: true,
        reply: true,
        repair: false,
        tries_left: 1,
        budget: crate::Budget::Left,
        merging: false,
        starts_left: 1,
        rounds: MOST,
        answered: 0,
        disagreed: false,
        progress: New,
    };

    #[test]
    fn permission_to_read_is_neither_a_right_to_answer_nor_a_right_to_change() {
        assert_eq!(
            next(Standing {
                reply: false,
                ..NEW
            }),
            Evaluate
        );
        for opinion in [Opinion::Question, Opinion::Disagree] {
            let read = Standing {
                starts_left: 0,
                progress: Read(opinion),
                ..NEW
            };
            assert_eq!(next(read), Reply);
            assert_eq!(
                next(Standing {
                    reply: false,
                    ..read
                }),
                Ask(Owner::NoAnswer)
            );
        }
        for (opinion, reason) in [
            (Opinion::Inside, Owner::Repair),
            (Opinion::Outside, Owner::Wider),
            (Opinion::Unsure, Owner::Unsure),
        ] {
            assert_eq!(
                next(Standing {
                    progress: Read(opinion),
                    ..NEW
                }),
                Ask(reason)
            );
        }
    }

    #[test]
    fn the_builder_cannot_grant_itself_a_repair_or_a_reply() {
        let one = Standing {
            progress: Read(Opinion::Inside),
            ..NEW
        };
        assert_eq!(next(one), Ask(Owner::Repair));
        let yes = Standing {
            repair: true,
            reply: false,
            ..one
        };
        assert_eq!(next(yes), Repair);
        for (alternative, expected) in [
            (
                Standing {
                    progress: New,
                    ..yes
                },
                Evaluate,
            ),
            (
                Standing {
                    progress: Read(Opinion::Unsure),
                    ..yes
                },
                Ask(Owner::Unsure),
            ),
            (
                Standing {
                    progress: Read(Opinion::Outside),
                    ..yes
                },
                Ask(Owner::Wider),
            ),
            (
                Standing {
                    merging: true,
                    ..yes
                },
                Wait,
            ),
            (
                Standing {
                    tries_left: 0,
                    ..yes
                },
                Ask(Owner::Tries),
            ),
            (
                Standing {
                    answered: MOST,
                    ..yes
                },
                Ask(Owner::Rounds),
            ),
            (Standing { own: false, ..yes }, Quiet),
            (
                Standing {
                    current: false,
                    ..yes
                },
                Quiet,
            ),
            (
                Standing {
                    chosen: false,
                    ..yes
                },
                Quiet,
            ),
            (Standing { wait: true, ..yes }, Wait),
            (
                Standing {
                    progress: UnconfirmedRepair,
                    reply: true,
                    ..yes
                },
                Ask(Owner::CheckRepair),
            ),
            (
                Standing {
                    progress: Repaired,
                    ..yes
                },
                Ask(Owner::NoAnswer),
            ),
            (
                Standing {
                    progress: Repaired,
                    reply: true,
                    tries_left: 0,
                    ..yes
                },
                Reply,
            ),
            (
                Standing {
                    progress: Repaired,
                    ..one
                },
                Quiet,
            ),
        ] {
            assert_eq!(next(alternative), expected);
        }
    }

    #[test]
    fn the_same_proof_is_needed_after_the_wait() {
        for progress in [New, Read(Opinion::Question), Read(Opinion::Disagree)] {
            let ready = Standing { progress, ..NEW };
            assert_eq!(
                next(Standing {
                    wait: true,
                    ..ready
                }),
                Wait
            );
            for no in [
                Standing {
                    own: false,
                    ..ready
                },
                Standing {
                    chosen: false,
                    ..ready
                },
                Standing {
                    current: false,
                    ..ready
                },
                Standing {
                    evaluate: false,
                    ..ready
                },
            ] {
                assert_eq!(next(no), Quiet);
            }
        }
    }

    #[test]
    fn never_start_or_send_twice_after_a_restart() {
        for (progress, expected) in [
            (Evaluating, Wait),
            (Interrupted, Ask(Owner::Interrupted)),
            (Sending, Wait),
            (Unknown, Ask(Owner::UncertainSend)),
            (Answered, Quiet),
            (Referred, Quiet),
        ] {
            assert_eq!(next(Standing { progress, ..NEW }), expected);
        }
    }

    #[test]
    fn a_repeated_disagreement_and_the_last_answer_go_to_the_owner_once() {
        let again = Standing {
            disagreed: true,
            answered: 1,
            ..NEW
        };
        assert_eq!(next(again), Evaluate);
        assert_eq!(
            next(Standing {
                progress: Read(Opinion::Disagree),
                ..again
            }),
            Ask(Owner::Again)
        );
        assert_eq!(
            next(Standing {
                progress: Read(Opinion::Question),
                ..again
            }),
            Reply
        );
        for rounds in 1..=MOST {
            let end = Standing {
                progress: Answered,
                rounds,
                answered: rounds,
                ..NEW
            };
            assert_eq!(next(end), Ask(Owner::Rounds));
            assert_eq!(
                next(Standing {
                    progress: Referred,
                    ..end
                }),
                Quiet
            );
            assert_eq!(
                next(Standing {
                    current: false,
                    ..end
                }),
                Quiet
            );
        }
        assert_eq!(
            next(Standing {
                starts_left: 0,
                ..NEW
            }),
            Ask(Owner::Starts)
        );
    }
}
