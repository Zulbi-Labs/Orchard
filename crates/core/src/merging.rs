//! What a merge needs that nobody taps for, and what stops every merge of one change. See decision 023.

pub mod confirmed;

use crate::artifact::{Condition, Value, Values};

/// How an artifact type says what stands at its source about a merge of one of its artifacts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MergeOf {
    /// It is `true` while somebody holds it there, such as with a label.
    pub hold: String,
    /// What that is and who set it, in words of others.
    pub held_by: String,
    /// If one of them holds, its source merges it by itself. No hold of Orchard stops that.
    pub under_way: Vec<Condition>,
    /// Without all of them somebody still speaks against it, and without any nobody can tell.
    pub unopposed: Vec<Condition>,
    /// Exactly this version was checked there, and that ended well.
    pub checked: Vec<Condition>,
    /// Its source has no check for it, so only Orchard's own can say something.
    pub no_checks: Vec<Condition>,
    /// Somebody who may do that approved exactly this version there.
    pub reviewed: Vec<Condition>,
}

/// The result behind this exact head of a pull request sent by Orchard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Work {
    #[default]
    LinkedOnly,
    Accepted,
    Replaced,
    Unaccepted,
    Unknown,
}

/// What Orchard itself knows about exactly this version.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InOrchard {
    /// The owner holds it in Orchard.
    pub held: bool,
    pub held_on_other_card: bool,
    /// This or another linked copy last reported a hold at the source.
    pub held_at_source: bool,
    /// Something else that knows the same change cannot tell whether somebody holds it.
    pub hold_unknown: bool,
    /// A reviewer found something, or the owner sent it back.
    pub opposed: bool,
    /// Orchard sent this exact commit for a result that the owner took back.
    pub taken_back: bool,
    pub work: Work,
    /// The push of this head has no certain answer yet.
    pub sending: bool,
    /// Every check of its project passed on it.
    pub checked: bool,
    /// Every review that its workflow asks for found nothing. If it asks for none, the owner accepted it.
    pub reviewed: bool,
    /// Its workflow asks for a review that did not end like that on it. No approval elsewhere stands in
    /// for that one.
    pub awaited: bool,
    pub place: Place,
}

/// Where a change is among the others of its task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// It stands on none, or on one that was merged as the commit that this one was built on.
    #[default]
    Free,
    /// The one that it stands on is not merged. Its work would go along.
    OnOpen,
    /// The one that it stands on was merged as something else than this one was built on. So nobody
    /// checked or reviewed both together.
    OnAnother,
    /// The branch contains the lower work, but the pull request has not confirmed the head.
    Unread,
    /// The design does not name it any more.
    Out,
}

impl Place {
    /// Check the current dependency and any commit already brought along. A settled dependency can still have an unknown head.
    pub fn of(out: bool, below_merged: Option<bool>, same_commit: Option<bool>) -> Self {
        match (out, below_merged, same_commit) {
            (_, Some(false), _) => Self::OnOpen,
            (true, _, _) => Self::Out,
            (_, Some(true), None) => Self::Unread,
            (_, _, Some(false)) => Self::OnAnother,
            _ => Self::Free,
        }
    }

    /// Only an open dependency would merge another change without its own decision.
    pub fn stops_tap(self) -> bool {
        self == Self::OnOpen
    }
}

/// Whether somebody holds it at its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldThere {
    /// The artifact type knows no hold.
    NoSuch,
    No,
    Yes,
    /// The artifact type can tell, and did not. **That is no "no".**
    Unknown,
}

/// Whether something may merge it now that nobody taps for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Merging {
    /// Nothing here speaks against it, or it is no merge.
    #[default]
    Free,
    Held,
    /// Nobody can tell whether somebody holds it.
    HoldUnknown,
    /// See [`Place`], like the next two. Only this one stops the owner's tap too.
    OnOpen,
    Out,
    /// Somebody wants changes first, or nobody can tell.
    Opposed,
    OnAnother,
    Unchecked,
    /// An approval at the source cannot clear this review in Orchard.
    Unreviewed,
    /// The source can still supply the missing review.
    NeedsApproval,
    TakenBack,
    Replaced,
    Unaccepted,
    Sending,
}

impl MergeOf {
    pub fn held(&self, now: &Values) -> HeldThere {
        match now.get(&self.hold) {
            Some(Value::YesNo(true)) => HeldThere::Yes,
            Some(Value::YesNo(false)) => HeldThere::No,
            _ => HeldThere::Unknown,
        }
    }

    /// Its source goes on with a merge that was asked for before.
    pub fn is_under_way(&self, now: &Values) -> bool {
        self.under_way
            .iter()
            .any(|one| one.holds(now) == Some(true))
    }
}

/// The same for an artifact type that may not have said anything about merges.
pub fn held_there(kind: Option<&MergeOf>, now: &Values) -> HeldThere {
    kind.map_or(HeldThere::NoSuch, |kind| kind.held(now))
}

impl Merging {
    pub const ON_OPEN: &str = "Merge the change below this one first.";
    pub const ON_ANOTHER: &str = "Orchard cannot confirm that these changes were checked together. Only you can merge this change.";
    pub const OUT: &str = "The design no longer includes this change. Only you can merge it.";
    pub const REPLACED: &str = "Newer work replaced this result.";
    pub const UNREVIEWED: &str =
        "The review in Orchard is not clear. Only you can merge this change.";
    pub const UNACCEPTED: &str = "This result still needs acceptance in Orchard.";

    /// `now` is empty if nobody could read it. What nobody knows is never a yes.
    pub fn of(kind: Option<&MergeOf>, now: &Values, here: InOrchard) -> Self {
        Self::reasons(kind, now, here)
            .first()
            .copied()
            .unwrap_or_default()
    }

    /// A failed look can conceal another stop, including an owner's refusal.
    pub fn reasons(kind: Option<&MergeOf>, now: &Values, here: InOrchard) -> Vec<Self> {
        let all = |of: fn(&MergeOf) -> &Vec<Condition>| {
            let conditions = kind.map(of).filter(|all| !all.is_empty());
            conditions.is_some_and(|all| all.iter().all(|one| one.holds(now) == Some(true)))
        };
        let mut reasons = Vec::new();
        let held = held_there(kind, now);
        let only_here = kind.is_none() || all(|kind| &kind.no_checks);
        let stops = [
            (
                here.held
                    || here.held_on_other_card
                    || here.held_at_source
                    || held == HeldThere::Yes,
                Self::Held,
            ),
            (
                held == HeldThere::Unknown || here.hold_unknown,
                Self::HoldUnknown,
            ),
            (here.place.stops_tap(), Self::OnOpen),
            (here.place == Place::Out, Self::Out),
            (here.taken_back, Self::TakenBack),
            (here.sending, Self::Sending),
            (here.work == Work::Replaced, Self::Replaced),
            (here.work == Work::Unaccepted, Self::Unaccepted),
            (
                here.opposed || kind.is_some() && !all(|kind| &kind.unopposed),
                Self::Opposed,
            ),
            (
                matches!(here.place, Place::OnAnother | Place::Unread),
                Self::OnAnother,
            ),
            (
                !(all(|kind| &kind.checked) || only_here && here.checked),
                Self::Unchecked,
            ),
            (here.work == Work::Unknown || here.awaited, Self::Unreviewed),
        ];
        reasons.extend(stops.into_iter().filter_map(|(is, why)| is.then_some(why)));
        if !here.reviewed && !all(|kind| &kind.reviewed) {
            if kind.is_some_and(|kind| !kind.reviewed.is_empty()) {
                reasons.push(Self::NeedsApproval);
            } else if !reasons.contains(&Self::Unreviewed) {
                reasons.push(Self::Unreviewed);
            }
        }
        reasons
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artifact::{Of, Test};

    fn field(name: &str, test: Test) -> Condition {
        Condition {
            of: Of::Field(name.into()),
            test,
        }
    }

    fn kind() -> MergeOf {
        let yes = |name| vec![field(name, Test::Is(Value::YesNo(true)))];
        MergeOf {
            hold: "on_hold".into(),
            held_by: "held_by".into(),
            under_way: yes("in_queue"),
            unopposed: vec![field("against", Test::AtMost(0.0))],
            checked: yes("green"),
            no_checks: vec![field("checks", Test::Is(Value::Text("none".into())))],
            reviewed: vec![field("approvals", Test::AtLeast(1.0))],
        }
    }

    /// Everything at its source is as it should be.
    fn good() -> Values {
        let all = [
            ("on_hold", Value::YesNo(false)),
            ("against", Value::Number(0.0)),
            ("green", Value::YesNo(true)),
            ("checks", Value::Text("passed".into())),
            ("approvals", Value::Number(1.0)),
        ];
        all.map(|(name, value)| (name.to_owned(), value)).into()
    }

    fn with(name: &str, value: Option<Value>) -> Values {
        let mut all = good();
        match value {
            Some(value) => all.insert(name.into(), value),
            None => all.remove(name),
        };
        all
    }

    const NOTHING: InOrchard = InOrchard {
        held: false,
        held_on_other_card: false,
        held_at_source: false,
        hold_unknown: false,
        opposed: false,
        taken_back: false,
        work: Work::LinkedOnly,
        sending: false,
        checked: false,
        reviewed: false,
        awaited: false,
        place: Place::Free,
    };
    const ALL: InOrchard = InOrchard {
        held: false,
        held_on_other_card: false,
        held_at_source: false,
        hold_unknown: false,
        opposed: false,
        taken_back: false,
        work: Work::LinkedOnly,
        sending: false,
        checked: true,
        reviewed: true,
        awaited: false,
        place: Place::Free,
    };

    /// A hold still says more, and what speaks against this one alone comes before the place.
    #[test]
    fn it_merges_only_from_the_bottom_and_as_it_was_built() {
        let kind = kind();
        let at = |place, held| InOrchard { place, held, ..ALL };
        for (out, merged, same, expected) in [
            (false, None, None, Place::Free),
            (false, Some(true), Some(true), Place::Free),
            (false, Some(false), Some(true), Place::OnOpen),
            (true, Some(false), Some(false), Place::OnOpen),
            (true, Some(true), Some(true), Place::Out),
            (false, Some(true), None, Place::Unread),
            (false, Some(true), Some(false), Place::OnAnother),
            (false, None, Some(false), Place::OnAnother),
        ] {
            let actual = Place::of(out, merged, same);
            assert_eq!(actual, expected);
            assert_eq!(actual.stops_tap(), expected == Place::OnOpen);
        }
        for (place, why) in [
            (Place::Free, Merging::Free),
            (Place::OnOpen, Merging::OnOpen),
            (Place::Out, Merging::Out),
            (Place::Unread, Merging::OnAnother),
            (Place::OnAnother, Merging::OnAnother),
        ] {
            assert_eq!(Merging::of(Some(&kind), &good(), at(place, false)), why);
            assert_eq!(Merging::of(None, &good(), at(place, false)), why);
            let held = Merging::of(Some(&kind), &good(), at(place, true));
            assert_eq!(held, Merging::Held);
        }
        let against = with("against", Some(Value::Number(1.0)));
        let both = Merging::of(Some(&kind), &against, at(Place::OnAnother, false));
        assert_eq!(both, Merging::Opposed);
    }

    #[test]
    fn only_a_hold_an_open_dependency_or_removal_comes_before_withdrawal() {
        let back = InOrchard {
            taken_back: true,
            ..NOTHING
        };
        for (also, expected) in [
            (InOrchard { held: true, ..back }, Merging::Held),
            (
                InOrchard {
                    hold_unknown: true,
                    ..back
                },
                Merging::HoldUnknown,
            ),
            (
                InOrchard {
                    place: Place::OnOpen,
                    ..back
                },
                Merging::OnOpen,
            ),
            (
                InOrchard {
                    place: Place::Out,
                    ..back
                },
                Merging::Out,
            ),
            (
                InOrchard {
                    place: Place::OnAnother,
                    ..back
                },
                Merging::TakenBack,
            ),
            (
                InOrchard {
                    sending: true,
                    ..back
                },
                Merging::TakenBack,
            ),
            (
                InOrchard {
                    work: Work::Replaced,
                    ..back
                },
                Merging::TakenBack,
            ),
            (
                InOrchard {
                    work: Work::Unaccepted,
                    ..back
                },
                Merging::TakenBack,
            ),
            (
                InOrchard {
                    work: Work::Unknown,
                    ..back
                },
                Merging::TakenBack,
            ),
            (
                InOrchard {
                    opposed: true,
                    ..back
                },
                Merging::TakenBack,
            ),
            (
                InOrchard {
                    awaited: true,
                    ..back
                },
                Merging::TakenBack,
            ),
        ] {
            assert_eq!(
                Merging::of(Some(&kind()), &good(), also),
                expected,
                "{also:?}"
            );
        }
        for field in ["green", "approvals"] {
            assert_eq!(
                Merging::of(Some(&kind()), &with(field, None), back),
                Merging::TakenBack
            );
        }
    }

    #[test]
    fn everything_at_its_source_is_enough() {
        assert_eq!(Merging::of(Some(&kind()), &good(), NOTHING), Merging::Free);
    }

    #[test]
    fn a_hold_stops_it_wherever_it_was_set() {
        let mine = InOrchard { held: true, ..ALL };
        assert_eq!(Merging::of(Some(&kind()), &good(), mine), Merging::Held);
        assert_eq!(Merging::of(None, &good(), mine), Merging::Held);
        let label = with("on_hold", Some(Value::YesNo(true)));
        assert_eq!(Merging::of(Some(&kind()), &label, ALL), Merging::Held);
        // Orchard's own is known also if nobody can read the other.
        let unread = Values::new();
        assert_eq!(Merging::of(Some(&kind()), &unread, mine), Merging::Held);
    }

    #[test]
    fn what_nobody_knows_is_never_a_yes() {
        let of = |name| Merging::of(Some(&kind()), &with(name, None), NOTHING);
        assert_eq!(of("on_hold"), Merging::HoldUnknown);
        assert_eq!(of("against"), Merging::Opposed);
        assert_eq!(of("green"), Merging::Unchecked);
        assert_eq!(of("approvals"), Merging::NeedsApproval);
        let unread = Merging::of(Some(&kind()), &Values::new(), ALL);
        assert_eq!(unread, Merging::HoldUnknown);
        // Another one that knows the same change cannot tell, and that this one sees no hold is no answer.
        let other = InOrchard {
            hold_unknown: true,
            ..ALL
        };
        for kind in [Some(&kind()), None] {
            assert_eq!(Merging::of(kind, &good(), other), Merging::HoldUnknown);
        }
        // An artifact type that cannot say whether anybody is against it.
        let silent = MergeOf {
            unopposed: vec![],
            ..kind()
        };
        let silent = Merging::of(Some(&silent), &good(), ALL);
        assert_eq!(silent, Merging::Opposed);
    }

    #[test]
    fn whoever_wants_changes_is_heard_whatever_orchard_knows() {
        let against = with("against", Some(Value::Number(1.0)));
        assert_eq!(Merging::of(Some(&kind()), &against, ALL), Merging::Opposed);
        let here = InOrchard {
            opposed: true,
            ..ALL
        };
        assert_eq!(Merging::of(Some(&kind()), &good(), here), Merging::Opposed);
        assert_eq!(Merging::of(None, &good(), here), Merging::Opposed);
    }

    #[test]
    fn orchards_own_checks_count_only_where_its_source_has_none() {
        let mut now = with("green", Some(Value::YesNo(false)));
        assert_eq!(Merging::of(Some(&kind()), &now, ALL), Merging::Unchecked);
        now.insert("checks".into(), Value::Text("none".into()));
        assert_eq!(Merging::of(Some(&kind()), &now, ALL), Merging::Free);
        assert_eq!(
            Merging::of(Some(&kind()), &now, NOTHING),
            Merging::Unchecked
        );
    }

    #[test]
    fn a_review_in_orchard_is_one_too() {
        let now = with("approvals", Some(Value::Number(0.0)));
        assert_eq!(Merging::of(Some(&kind()), &now, ALL), Merging::Free);
        let without = InOrchard {
            reviewed: false,
            ..ALL
        };
        assert_eq!(
            Merging::of(Some(&kind()), &now, without),
            Merging::NeedsApproval
        );
    }

    #[test]
    fn an_approval_elsewhere_is_no_review_that_the_workflow_asks_for() {
        let awaited = InOrchard {
            awaited: true,
            ..ALL
        };
        for kind in [Some(&kind()), None] {
            assert_eq!(Merging::of(kind, &good(), awaited), Merging::Unreviewed);
        }
    }

    #[test]
    fn a_kind_that_says_nothing_about_merges_needs_all_of_it_in_orchard() {
        assert_eq!(Merging::of(None, &good(), NOTHING), Merging::Unchecked);
        let checked = InOrchard {
            reviewed: false,
            ..ALL
        };
        assert_eq!(Merging::of(None, &good(), checked), Merging::Unreviewed);
        assert_eq!(Merging::of(None, &good(), ALL), Merging::Free);
    }

    #[test]
    fn one_that_its_source_merges_already_is_told() {
        assert!(!kind().is_under_way(&good()));
        assert!(kind().is_under_way(&with("in_queue", Some(Value::YesNo(true)))));
    }
}
