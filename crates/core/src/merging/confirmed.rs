//! The owner's permission to make one reviewed change ready and merge it once.

use super::{InOrchard, MergeOf, Merging, Place, Values};

/// A checked list of zero required checks is different from a missing reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checks {
    None,
    Waiting,
    Passed,
    Failed,
    Unknown,
}

impl Checks {
    pub fn can_confirm(self) -> bool {
        matches!(self, Self::None | Self::Passed)
    }

    /// Only this owner's confirmation can stand in for an empty list. The
    /// source still has to affirm that it has no checks or that they passed.
    pub fn merging(
        self,
        kind: Option<&MergeOf>,
        fields: &Values,
        mut here: InOrchard,
        below: &str,
        warning: Option<(Place, &str)>,
    ) -> Merging {
        // Only the owner who saw this exact warning can cross it.
        if matches!(here.place, Place::OnAnother | Place::Unread)
            && warning == Some((here.place, below))
        {
            here.place = Place::Free;
        }
        if self == Self::None && kind.is_some() {
            here.checked = true;
        }
        let state = Merging::of(kind, fields, here);
        if !self.can_confirm() && state == Merging::Free {
            Merging::Unchecked
        } else {
            state
        }
    }
}

/// The exact comparison the owner saw. A moving target matters through its
/// branch and the difference from the merge base, never through its tip alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reviewed<'a> {
    pub task: &'a str,
    pub change: &'a str,
    pub publication: &'a str,
    pub repository: &'a str,
    pub number: i64,
    pub head: &'a str,
    pub base: &'a str,
    pub difference: &'a str,
    /// What was known about the lower commit when the owner saw the warning.
    pub warning: Option<(Place, &'a str)>,
    pub result: &'a str,
    pub design: &'a str,
    /// Covers the published attempt, proof and required workflow reviews.
    pub evidence: &'a str,
    /// Covers the account, artifact type, effective rights, merge method and queue.
    pub terms: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    MakeReady,
    Merge,
}

/// A started operation has an action receipt. Losing the answer never
/// returns that operation to the list of things Orchard may start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Pending,
    Running(Step),
    Unsure(Step),
    MadeReady,
    InQueue,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    Change,
    Head,
    Base,
    Difference,
    Lower,
    Design,
    Result,
    Evidence,
    Terms,
    DraftAgain,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repository {
    Draft,
    Waiting,
    Ready,
    Queued,
    Closed,
    Merged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading<'a> {
    pub reviewed: Reviewed<'a>,
    pub repository: Repository,
    pub merging: Merging,
    pub scope: crate::review::Scope,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    Running(Step),
    Evidence,
    Reading,
    Kind,
    Scope,
    Paused,
    Repository,
    Merge(Merging),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Wait(Waiting),
    AskAgain(Changed),
    Start(Step),
    Reconcile(Step),
    End,
}

impl Reviewed<'_> {
    fn changed(self, now: Reviewed<'_>) -> Option<Changed> {
        if (
            self.task,
            self.change,
            self.publication,
            self.repository,
            self.number,
        ) != (
            now.task,
            now.change,
            now.publication,
            now.repository,
            now.number,
        ) {
            return Some(Changed::Change);
        }
        if self.warning != now.warning && matches!(now.warning, Some((Place::OnAnother, _))) {
            return Some(Changed::Lower);
        }
        [
            (self.head, now.head, Changed::Head),
            (self.base, now.base, Changed::Base),
            (self.difference, now.difference, Changed::Difference),
            (self.design, now.design, Changed::Design),
            (self.result, now.result, Changed::Result),
            (self.evidence, now.evidence, Changed::Evidence),
            (self.terms, now.terms, Changed::Terms),
        ]
        .into_iter()
        .find_map(|(was, is, why)| (was != is).then_some(why))
        .or_else(|| (self.warning != now.warning).then_some(Changed::Terms))
    }

    /// Only the owner can create a pending confirmation. A missing reading,
    /// including incomplete proof or scope, can never advance it.
    pub fn next(self, progress: Progress, fresh: Option<Reading<'_>>) -> Next {
        match progress {
            Progress::Running(step) => return Next::Wait(Waiting::Running(step)),
            Progress::Unsure(step) => return Next::Reconcile(step),
            Progress::InQueue => return Next::Reconcile(Step::Merge),
            Progress::Ended => return Next::End,
            Progress::Pending | Progress::MadeReady => {}
        }
        let Some(now) = fresh else {
            return Next::Wait(Waiting::Evidence);
        };
        if let Some(why) = self.changed(now.reviewed) {
            return Next::AskAgain(why);
        }
        match now.scope {
            crate::review::Scope::Unknown => return Next::Wait(Waiting::Scope),
            crate::review::Scope::Outside => return Next::AskAgain(Changed::Evidence),
            crate::review::Scope::Inside => {}
        }
        match now.repository {
            Repository::Merged => Next::End,
            Repository::Closed => Next::AskAgain(Changed::Closed),
            Repository::Queued => Next::Reconcile(Step::Merge),
            Repository::Draft if progress == Progress::MadeReady => {
                Next::AskAgain(Changed::DraftAgain)
            }
            Repository::Draft | Repository::Ready | Repository::Waiting
                if matches!(
                    now.merging,
                    Merging::Held | Merging::HoldUnknown | Merging::OnOpen | Merging::OnAnother
                ) =>
            {
                Next::Wait(Waiting::Merge(now.merging))
            }
            Repository::Draft => Next::Start(Step::MakeReady),
            Repository::Ready if now.merging == Merging::Free => Next::Start(Step::Merge),
            Repository::Waiting if now.merging == Merging::Free => Next::Wait(Waiting::Repository),
            Repository::Waiting | Repository::Ready => Next::Wait(Waiting::Merge(now.merging)),
        }
    }
}

/// Ending the question must not grant permission to any rule. The draft
/// guard still applies to every action the owner never approved.
pub fn can_ask_about_rules(kind: &str, fields: &crate::artifact::Values) -> bool {
    kind != "orchard/pull-request"
        || !matches!(fields.get("state"), Some(crate::artifact::Value::Text(s)) if s == "merged")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Next::{AskAgain, End, Reconcile, Start, Wait};
    use Progress::{Ended, InQueue, MadeReady, Pending, Running, Unsure};
    use Step::{MakeReady, Merge};

    const YES: Reviewed<'static> = Reviewed {
        task: "t1",
        change: "t1-1",
        publication: "s1",
        repository: "github.com/tide/timer",
        number: 42,
        head: "work",
        base: "main",
        difference: "files",
        warning: None,
        result: "result",
        design: "design",
        evidence: "checks and reviews",
        terms: "squash",
    };
    const OPEN: Reading<'static> = Reading {
        reviewed: YES,
        repository: Repository::Ready,
        merging: Merging::Free,
        scope: crate::review::Scope::Inside,
    };

    #[test]
    fn merging_ends_the_question_without_agreeing_to_any_rule() {
        use crate::artifact::{Value, Values};
        let mut fields = Values::new();
        for (kind, state, ask) in [
            ("orchard/pull-request", "open", true),
            ("orchard/pull-request", "merged", false),
            ("other/place", "merged", true),
        ] {
            fields.insert("state".into(), Value::Text(state.into()));
            assert_eq!(can_ask_about_rules(kind, &fields), ask);
        }
    }

    #[test]
    fn a_review_must_still_say_that_the_change_is_in_scope() {
        use crate::review::Scope;
        for repository in [Repository::Draft, Repository::Ready] {
            let mut now = Reading {
                repository,
                scope: Scope::Unknown,
                ..OPEN
            };
            assert_eq!(YES.next(Pending, Some(now)), Wait(Waiting::Scope));
            now.scope = Scope::Outside;
            assert_eq!(YES.next(Pending, Some(now)), AskAgain(Changed::Evidence));
        }
    }

    #[test]
    fn a_missing_answer_is_not_a_known_mismatch() {
        let unread = Reviewed {
            warning: Some((Place::Unread, "Data")),
            ..YES
        };
        let different = Reviewed {
            warning: Some((Place::OnAnother, "Data")),
            ..YES
        };
        assert_eq!(YES.changed(unread), Some(Changed::Terms));
        assert_eq!(unread.changed(different), Some(Changed::Lower));
        assert_eq!(different.changed(unread), Some(Changed::Terms));
        assert_eq!(unread.changed(YES), Some(Changed::Terms));
        assert_eq!(unread.changed(unread), None);
    }

    #[test]
    fn only_the_reviewed_change_can_go_on() {
        for (reviewed, why) in [
            (
                Reviewed {
                    warning: Some((Place::OnAnother, "Data")),
                    ..YES
                },
                Changed::Lower,
            ),
            (
                Reviewed {
                    task: "other",
                    ..YES
                },
                Changed::Change,
            ),
            (
                Reviewed {
                    change: "t1-2",
                    ..YES
                },
                Changed::Change,
            ),
            (
                Reviewed {
                    publication: "s2",
                    ..YES
                },
                Changed::Change,
            ),
            (
                Reviewed {
                    repository: "github.com/shore/timer",
                    ..YES
                },
                Changed::Change,
            ),
            (Reviewed { number: 43, ..YES }, Changed::Change),
            (Reviewed { head: "new", ..YES }, Changed::Head),
            (
                Reviewed {
                    base: "stable",
                    ..YES
                },
                Changed::Base,
            ),
            (
                Reviewed {
                    difference: "other",
                    ..YES
                },
                Changed::Difference,
            ),
            (
                Reviewed {
                    result: "other",
                    ..YES
                },
                Changed::Result,
            ),
            (
                Reviewed {
                    design: "other",
                    ..YES
                },
                Changed::Design,
            ),
            (
                Reviewed {
                    evidence: "review withdrawn",
                    ..YES
                },
                Changed::Evidence,
            ),
            (
                Reviewed {
                    terms: "rebase",
                    ..YES
                },
                Changed::Terms,
            ),
        ] {
            for merging in [Merging::Free, Merging::Held] {
                assert_eq!(
                    YES.next(
                        Pending,
                        Some(Reading {
                            reviewed,
                            merging,
                            ..OPEN
                        })
                    ),
                    AskAgain(why)
                );
            }
        }
    }

    #[test]
    fn a_hold_pauses_both_steps_and_a_fresh_reading_can_resume_them() {
        let draft = Reading {
            repository: Repository::Draft,
            ..OPEN
        };
        for reading in [OPEN, draft] {
            for merging in [
                Merging::Held,
                Merging::HoldUnknown,
                Merging::OnOpen,
                Merging::OnAnother,
            ] {
                assert_eq!(
                    YES.next(Pending, Some(Reading { merging, ..reading })),
                    Wait(Waiting::Merge(merging))
                );
            }
        }
        assert_eq!(YES.next(Pending, None), Wait(Waiting::Evidence));
        assert_eq!(YES.next(Pending, Some(draft)), Start(MakeReady));
        assert_eq!(
            YES.next(MadeReady, Some(draft)),
            AskAgain(Changed::DraftAgain)
        );
        // Asking for approval may require making the draft ready first.
        let waiting = Reading {
            merging: Merging::NeedsApproval,
            ..draft
        };
        assert_eq!(YES.next(Pending, Some(waiting)), Start(MakeReady));
        for merging in [
            Merging::Opposed,
            Merging::Unchecked,
            Merging::Unreviewed,
            Merging::NeedsApproval,
        ] {
            assert_eq!(
                YES.next(Pending, Some(Reading { merging, ..OPEN })),
                Wait(Waiting::Merge(merging))
            );
            assert_eq!(
                YES.next(MadeReady, Some(Reading { merging, ..OPEN })),
                Wait(Waiting::Merge(merging))
            );
        }
        assert_eq!(
            YES.next(
                MadeReady,
                Some(Reading {
                    repository: Repository::Waiting,
                    ..OPEN
                })
            ),
            Wait(Waiting::Repository)
        );
        assert_eq!(YES.next(MadeReady, Some(OPEN)), Start(Merge));
        assert_eq!(YES.next(Pending, Some(OPEN)), Start(Merge));
    }

    #[test]
    fn no_second_send_after_a_lost_answer_or_a_queue_entry() {
        for step in [Merge, MakeReady] {
            for now in [None, Some(OPEN)] {
                assert_eq!(YES.next(Running(step), now), Wait(Waiting::Running(step)));
                assert_eq!(YES.next(Unsure(step), now), Reconcile(step));
                assert_eq!(YES.next(InQueue, now), Reconcile(Merge));
                assert_eq!(YES.next(Ended, now), End);
            }
        }
        for (repository, next) in [
            (Repository::Queued, Reconcile(Merge)),
            (Repository::Merged, End),
            (Repository::Closed, AskAgain(Changed::Closed)),
        ] {
            assert_eq!(
                YES.next(Pending, Some(Reading { repository, ..OPEN })),
                next
            );
        }
    }
}
