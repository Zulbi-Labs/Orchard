// Decides: rights, start
//! What a later reading can let through after Resume. A forecast grants no right.
use crate::{
    artifact::{Decision, Limit, No},
    merging::{
        Merging,
        confirmed::{Next, Step, Waiting},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forecast {
    NotAutomatic,
    Now,
    When(&'static str),
}

use Forecast::{NotAutomatic, Now, When};

impl Forecast {
    pub fn rule(decision: &Decision) -> Self {
        if !decision.armed() {
            return NotAutomatic;
        }
        decision
            .reasons
            .first()
            .map_or(Now, |why| When(why.ends_when()))
    }
}

/// Orchard and the source can both report a hold or an objection. Only the
/// former needs the owner's tap here.
#[derive(Clone, Copy, Debug, Default)]
pub struct InProject {
    pub held: bool,
    pub opposed: bool,
}

impl InProject {
    fn merge(self, why: Merging) -> Forecast {
        match why {
            Merging::Held if !self.held => When("the hold at the source is lifted"),
            Merging::Opposed if !self.opposed => When("the objection at the source is cleared"),
            other => {
                let mut decision = Decision::default();
                decision.merge(other);
                Forecast::rule(&decision)
            }
        }
    }

    pub fn rule(self, why: &No, unplaced: bool, input: Option<&Limit>) -> Forecast {
        if let No::Merging(why) = why {
            return self.merge(*why);
        }
        let mut decision = Decision::default();
        decision.record(why.clone(), unplaced, input);
        Forecast::rule(&decision)
    }

    /// Once the merge itself is in flight there is no second send. Making
    /// ready can still be followed by a merge under the same confirmation.
    pub fn confirmed(self, next: Next) -> Option<(Step, Forecast)> {
        let when = match next {
            Next::Start(step) => return Some((step, Now)),
            Next::End
            | Next::AskAgain(_)
            | Next::Reconcile(Step::Merge)
            | Next::Wait(Waiting::Running(Step::Merge)) => return None,
            Next::Reconcile(Step::MakeReady) | Next::Wait(Waiting::Running(Step::MakeReady)) => {
                When("the draft is ready")
            }
            Next::Wait(Waiting::Evidence) => When("Orchard can verify the reviewed work"),
            Next::Wait(Waiting::Reading) => When("Orchard can read the pull request"),
            Next::Wait(Waiting::Kind) => When("Orchard can verify how it merges"),
            Next::Wait(Waiting::Scope) => When("Orchard can check what the review covered"),
            Next::Wait(Waiting::Paused) => When("the project goes on"),
            Next::Wait(Waiting::Repository) => When("GitHub allows the merge"),
            Next::Wait(Waiting::Merge(why)) => self.merge(why),
        };
        (when != NotAutomatic).then_some((Step::Merge, when))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artifact::Drafted;
    use crate::rollout::{Crossed, Hold, PauseStop, WaitFor, Why};

    #[test]
    fn a_temporary_wait_does_not_hide_the_need_for_an_owner() {
        use crate::artifact::Reason;
        let mut decision = Decision::default();
        decision.add(true, Reason::Unlisted);
        decision.add(true, Reason::OtherCard);
        assert_eq!(
            Forecast::rule(&decision),
            When(Reason::Unlisted.ends_when())
        );
        decision.add(true, Reason::Held);
        assert_eq!(Forecast::rule(&decision), NotAutomatic);
    }

    #[test]
    fn every_wait_that_can_clear_without_the_owner_has_a_row() {
        let here = InProject::default();
        let step = Limit::Step {
            from: "share".into(),
            step: 1.,
            at_least: None,
            at_most: None,
        };
        for (why, listed) in [
            (No::NotTheirs, false),
            (No::NotConfirmed, false),
            (No::OnlyOwner, false),
            (No::Draft(Drafted::No), true),
            (No::Draft(Drafted::Unknown), true),
            (No::Draft(Drafted::Untold), false),
            (No::Draft(Drafted::Still), false),
            (No::Draft(Drafted::Unapproved), false),
            (No::Paused, true),
            (No::Rests, false),
            (No::Unplaced, true),
            (No::Condition(0), true),
            (No::Input("share".into()), false),
            (No::Already, true),
            (No::TooSoon, true),
            (No::TooOften, false),
            (No::NothingLeft, true),
            (No::Pause, true),
            (No::NoMoreTries, true),
            (No::AtWork, true),
        ] {
            assert_eq!(
                here.rule(&why, false, None) != NotAutomatic,
                listed,
                "{why:?}"
            );
        }
        assert_ne!(
            here.rule(&No::Input("share".into()), false, Some(&step)),
            NotAutomatic
        );
        assert_ne!(here.rule(&No::Rests, true, None), NotAutomatic);
        for (why, listed) in [
            (Merging::Free, true),
            (Merging::Held, true),
            (Merging::HoldUnknown, true),
            (Merging::OnOpen, true),
            (Merging::Out, false),
            (Merging::Opposed, true),
            (Merging::OnAnother, true),
            (Merging::Unchecked, true),
            (Merging::Unreviewed, true),
            (Merging::NeedsApproval, true),
            (Merging::TakenBack, false),
            (Merging::Replaced, true),
            (Merging::Unaccepted, true),
            (Merging::Sending, true),
        ] {
            let rule = here.rule(&No::Merging(why), false, None);
            let confirmed = here.confirmed(Next::Wait(Waiting::Merge(why)));
            assert_eq!(rule != NotAutomatic, listed, "{why:?}");
            assert_eq!(confirmed, listed.then_some((Step::Merge, rule)), "{why:?}");
        }
        let owner = InProject {
            held: true,
            opposed: true,
        };
        for why in [Merging::Held, Merging::Opposed] {
            assert_eq!(owner.rule(&No::Merging(why), false, None), NotAutomatic);
            assert_eq!(owner.confirmed(Next::Wait(Waiting::Merge(why))), None);
        }
        for why in [
            Waiting::Running(Step::MakeReady),
            Waiting::Evidence,
            Waiting::Reading,
            Waiting::Kind,
            Waiting::Scope,
            Waiting::Paused,
            Waiting::Repository,
        ] {
            assert!(
                matches!(
                    here.confirmed(Next::Wait(why)),
                    Some((Step::Merge, When(_)))
                ),
                "{why:?}"
            );
        }
        assert_eq!(
            here.confirmed(Next::Wait(Waiting::Running(Step::Merge))),
            None
        );
        assert_eq!(here.confirmed(Next::Reconcile(Step::Merge)), None);
        assert!(here.confirmed(Next::Reconcile(Step::MakeReady)).is_some());
        for (hold, stop) in [
            (Hold::Owner, PauseStop::Owner),
            (Hold::Project, PauseStop::Owner),
            (Hold::NewerDesign, PauseStop::Owner),
            (Hold::TaskIsOver, PauseStop::Ended),
            (Hold::KindChanged, PauseStop::Unchecked),
            (Hold::LinkEnded, PauseStop::Ended),
        ] {
            assert_eq!(Why::Hold(hold).after_pause(), Err(stop));
        }
        for (why, wait) in [
            (Why::Hold(Hold::NeedsPerson), WaitFor::Checks),
            (Why::Moving, WaitFor::Move),
            (Why::TriesAt(0), WaitFor::Retry),
            (Why::FlagUnknown, WaitFor::Flag),
            (Why::NotMerged, WaitFor::Merge),
            (Why::NotLive(String::new()), WaitFor::Release),
            (Why::CannotTellLive(String::new()), WaitFor::Release),
            (Why::Watching { over: 0, of: 1 }, WaitFor::Checks),
            (
                Why::NotGood(Crossed {
                    watch: 0,
                    value: 1.,
                }),
                WaitFor::Checks,
            ),
            (Why::NumberUnknown(0), WaitFor::Checks),
            (Why::Gap(0), WaitFor::Checks),
            (Why::TooLittle { watch: 0, has: 0. }, WaitFor::Checks),
            (Why::ClockWentBack, WaitFor::Checks),
            (Why::LogsAreFetched, WaitFor::Logs),
            (Why::LogsAreRead, WaitFor::Logs),
            (Why::LogsUnknown(0), WaitFor::Logs),
        ] {
            assert_eq!(why.after_pause(), Ok(wait), "{why:?}");
        }
    }
}
