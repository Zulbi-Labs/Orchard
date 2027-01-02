//! The end of a flag that everyone has: out of the code, live without it everywhere, and then gone at
//! its source, see decision 020. Orchard deletes nothing by itself. This only says what is so now and
//! whether the owner may be asked. Everything here gets the time and what was read as a value.

use crate::rollout::{Ended, is};

pub const DAY: i64 = 24 * 60 * 60_000;
/// How long a source may go on showing a flag that was deleted.
const SHOWS: i64 = 5 * 60_000;

/// Only facts in the same uninterrupted stretch can be combined. The source
/// of a flag may restore it while nobody can tell what is deployed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Resumed,
    MergeChanged,
    PlacesChanged,
    Unclear,
    RolledBack,
    /// A change from an explicit no to yes.
    Deployed,
    Live,
}

/// Which answers must be obtained again. Even an in-flight answer may
/// describe the previous stretch, so a barrier counts looks already begun.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Again {
    pub places: bool,
    pub flag: bool,
}

impl Evidence {
    /// A continuing yes is the only deployment reading that leaves a
    /// previous absence in order. A confirmed 100% variant stands on its
    /// own through a merge while the cleanup is still being deployed.
    pub fn again(self) -> Again {
        use Evidence::*;
        match self {
            Live => Again {
                places: false,
                flag: false,
            },
            Deployed => Again {
                places: false,
                flag: true,
            },
            MergeChanged => Again {
                places: true,
                flag: false,
            },
            Resumed | PlacesChanged | Unclear | RolledBack => Again {
                places: true,
                flag: true,
            },
        }
    }
}

/// Facts that can still be combined, never permission to act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stretch {
    pub live: bool,
    pub gone: bool,
}

impl Stretch {
    pub fn complete(self) -> bool {
        self.live && self.gone
    }

    /// A flag that is still there can itself supply the approved variant.
    pub fn everyone(self, flag: Flag) -> bool {
        match flag {
            Flag::Gone => self.complete(),
            Flag::There { .. } => self.live || flag.everyone(),
            Flag::Unknown => false,
        }
    }
}

/// The flag by the last look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flag {
    /// Nobody could read it.
    Unknown,
    Gone,
    There {
        /// `None` if it can be read and has no share any more.
        share: Option<f64>,
        /// People get what the design says, such as the right variant.
        as_agreed: bool,
    },
}

impl Flag {
    pub fn everyone(self) -> bool {
        matches!(self, Self::There { share: Some(share), as_agreed: true } if is(share, 100.0))
    }
}

/// Where the change is that takes the flag out of the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// Nobody has begun it.
    Names,
    /// The same, and other work of this task has to be over first.
    Busy,
    /// It was begun and is not merged.
    Leaves,
    Merged,
}

/// Whether the merged change runs at one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runs {
    Yes,
    /// `before` if it ran there once, so somebody took it back.
    No {
        before: bool,
    },
    /// Also if nobody looked. **Unknown is never live.**
    CannotTell,
}

/// How often the flag is still read, by its source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reads {
    /// Its artifact type never says it.
    NobodyCounts,
    /// Its artifact type can say it and does not now.
    Unknown,
    Times(f64),
}

/// Another task that has the same flag, and whose code can still ask for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Other {
    /// It still opens it there, or that task takes it out of its own code.
    Goes,
    /// Nothing there takes it out, such as after the owner kept it.
    Stays,
    /// It is only linked there, and no approved design says what becomes of it.
    Linked,
}

/// Whether the owner can delete it here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Can {
    Delete,
    /// Orchard only watched it.
    NotOpenedHere,
    /// Its artifact type has no way to do that, or cannot be used now.
    NoWay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tried {
    pub ended: Ended,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now<'a> {
    pub now: i64,
    pub flag: Flag,
    /// Since when everyone has it, see [`since`].
    pub since: Option<i64>,
    /// How many days the design leaves it there after that.
    pub days: i64,
    /// The flag or its place is not linked to the task any more, so no look there counts.
    pub link_ended: bool,
    /// There is a design that nobody approved yet.
    pub newer_design: bool,
    pub code: Code,
    /// One for each place that the task has.
    pub places: &'a [Runs],
    /// The owner confirmed that one of these is a place of the task. Without that the owner says that it
    /// runs: what an agent linked can hold it, and is no yes.
    pub confirmed: bool,
    /// The owner said that exactly this change runs.
    pub said: bool,
    pub reads: Reads,
    /// The other tasks whose code can still ask for it.
    pub others: &'a [Other],
    pub can: Can,
    /// The last time that somebody tried to delete it, for whichever task.
    pub tried: Option<Tried>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    /// The flag is gone and no code asks for it.
    Over,
    Stands(Why),
    /// Only the owner can say how it goes on.
    Asks(Ask),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// Everyone has it, and the design leaves it there until then.
    Waits(i64),
    Busy,
    NewerDesign,
    /// The change that takes it out is on its way, like any other.
    Leaves,
    /// Each with its place among those of the task.
    NotLive(usize),
    TakenBack(usize),
    CannotTellLive(usize),
    /// This one among the other tasks.
    OtherTask(usize),
    StillRead(f64),
    ReadsUnknown,
    FlagUnknown,
    LinkEnded,
    /// Its program runs now.
    Deleting,
    /// Its program ended, and its source has not confirmed absence yet.
    Shows,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Whether to take it out of the code, or to keep it.
    TakeOut,
    /// The same, for a flag that is gone already while the code still asks for it.
    TakeOutGone,
    /// Not everyone has it any more, or people get something else.
    TurnedBack(Option<f64>),
    /// No place can say whether the change runs.
    IsLive,
    /// Whether to keep it for this one among the other tasks, where nothing takes it out.
    OtherTask(usize),
    /// Whether this one among the other tasks needs it at all.
    LinkedTask(usize),
    Delete,
    /// Only at its source can this be done.
    DeleteThere,
}

/// Since when everyone has it. What nobody can read says nothing, so it stays as it was.
pub fn since(before: Option<i64>, flag: Flag, now: i64) -> Option<i64> {
    match flag {
        Flag::There { .. } if flag.everyone() => before.or(Some(now)),
        Flag::There { .. } | Flag::Gone => None,
        Flag::Unknown => before,
    }
}

pub fn next(given: &Now<'_>) -> Next {
    use Next::{Asks, Over, Stands};
    let Now {
        now, flag, tried, ..
    } = *given;
    if tried.is_some_and(|tried| tried.ended == Ended::Running) {
        return Stands(Why::Deleting);
    }
    if given.code == Code::Leaves {
        // What it does is right only as long as everyone has the new way.
        return match flag {
            Flag::There { share, .. } if !flag.everyone() && !given.link_ended => {
                Asks(Ask::TurnedBack(share))
            }
            _ => Stands(Why::Leaves),
        };
    }
    if given.link_ended {
        return Stands(Why::LinkEnded);
    }
    // Whether it happened shows only a look, and a second try has to wait for that. A clock that was set
    // back a little changes nothing about it.
    let is_new = |tried: &Tried| now.abs_diff(tried.at) < SHOWS.unsigned_abs();
    let may_have = |tried: &Tried| matches!(tried.ended, Ended::Did | Ended::Unsure);
    let checking = tried.is_some_and(|tried| may_have(&tried) && is_new(&tried));
    let share = match flag {
        // Code that still runs without the change asks for a flag that is no more.
        Flag::Gone if given.code == Code::Merged => None,
        Flag::Gone if given.code == Code::Busy => return Stands(Why::Busy),
        Flag::Gone if given.newer_design => return Stands(Why::NewerDesign),
        Flag::Gone => return Asks(Ask::TakeOutGone),
        Flag::Unknown if checking => return Stands(Why::Shows),
        Flag::Unknown => return Stands(Why::FlagUnknown),
        Flag::There { share, .. } => share,
    };
    if given.code != Code::Merged {
        if !flag.everyone() {
            return Asks(Ask::TurnedBack(share));
        }
        let until = given.since.unwrap_or(now) + given.days * DAY;
        return match () {
            () if now < until => Stands(Why::Waits(until)),
            () if given.code == Code::Busy => Stands(Why::Busy),
            () if given.newer_design => Stands(Why::NewerDesign),
            () => Asks(Ask::TakeOut),
        };
    }
    if let Some(stands) = not_live(given.places) {
        return Stands(stands);
    }
    if !given.confirmed && !given.said {
        return Asks(Ask::IsLive);
    }
    let stretch = Stretch {
        live: given.confirmed || given.said,
        gone: flag == Flag::Gone,
    };
    if stretch.complete() {
        return Over;
    }
    if checking {
        return Stands(Why::Shows);
    }
    let other = |wanted: Other| given.others.iter().position(|other| *other == wanted);
    if let Some(at) = other(Other::Goes) {
        return Stands(Why::OtherTask(at));
    }
    if let Some(at) = other(Other::Stays) {
        return Asks(Ask::OtherTask(at));
    }
    if let Some(at) = other(Other::Linked) {
        return Asks(Ask::LinkedTask(at));
    }
    match given.reads {
        Reads::Times(times) if times > 0.0 => return Stands(Why::StillRead(times)),
        // A number that is no count says nothing.
        Reads::Times(times) if times < 0.0 || times.is_nan() => return Stands(Why::ReadsUnknown),
        Reads::Unknown => return Stands(Why::ReadsUnknown),
        Reads::NobodyCounts | Reads::Times(_) => {}
    }
    Asks(match given.can {
        Can::Delete => Ask::Delete,
        Can::NotOpenedHere | Can::NoWay => Ask::DeleteThere,
    })
}

/// The first place that holds it up. One where somebody took the change back says more than one that it
/// did not reach yet.
fn not_live(places: &[Runs]) -> Option<Why> {
    let at = |wanted: Runs| places.iter().position(|runs| *runs == wanted);
    let back = at(Runs::No { before: true }).map(Why::TakenBack);
    let back = back.or_else(|| at(Runs::No { before: false }).map(Why::NotLive));
    back.or_else(|| at(Runs::CannotTell).map(Why::CannotTellLive))
}

impl Next {
    /// The owner may keep the flag now. Not while its change is on its way, because that would still
    /// take it out, and not while nobody knows whether it is gone.
    pub fn may_keep(self, code: Code) -> bool {
        code != Code::Leaves
            && !matches!(self, Self::Over | Self::Stands(Why::Deleting | Why::Shows))
    }

    /// Something is wrong that does not pass by itself, so a card about it is not folded.
    pub fn is_wrong(self) -> bool {
        matches!(
            self,
            Self::Stands(Why::TakenBack(_) | Why::LinkEnded) | Self::Asks(Ask::TurnedBack(_))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYONE: Flag = Flag::There {
        share: Some(100.0),
        as_agreed: true,
    };

    fn ready(places: &[Runs]) -> Now<'_> {
        Now {
            now: 20 * DAY,
            flag: EVERYONE,
            since: Some(0),
            days: 14,
            link_ended: false,
            newer_design: false,
            code: Code::Merged,
            places,
            confirmed: !places.is_empty(),
            said: false,
            reads: Reads::Times(0.0),
            others: &[],
            can: Can::Delete,
            tried: None,
        }
    }

    fn names<'a>() -> Now<'a> {
        Now {
            code: Code::Names,
            ..ready(&[])
        }
    }

    #[test]
    fn it_waits_as_long_as_the_design_says_and_asks_then() {
        let at = |now| {
            next(&Now {
                now,
                since: Some(DAY),
                ..names()
            })
        };
        assert_eq!(at(DAY), Next::Stands(Why::Waits(15 * DAY)));
        assert_eq!(at(15 * DAY - 1), Next::Stands(Why::Waits(15 * DAY)));
        assert_eq!(at(15 * DAY), Next::Asks(Ask::TakeOut));
    }

    #[test]
    fn the_days_begin_again_after_not_everyone_had_it() {
        let half = Flag::There {
            share: Some(50.0),
            as_agreed: true,
        };
        let other = Flag::There {
            share: Some(100.0),
            as_agreed: false,
        };
        assert_eq!(since(None, EVERYONE, 7), Some(7));
        assert_eq!(since(Some(3), EVERYONE, 7), Some(3));
        assert_eq!(since(Some(3), half, 7), None);
        assert_eq!(since(Some(3), other, 7), None);
        // What nobody can read is no change.
        assert_eq!(since(Some(3), Flag::Unknown, 7), Some(3));
        // Without the flag nobody gets what it gives.
        assert_eq!(since(Some(3), Flag::Gone, 7), None);
        for (flag, share) in [(half, 50.0), (other, 100.0)] {
            let back = Next::Asks(Ask::TurnedBack(Some(share)));
            assert_eq!(next(&Now { flag, ..names() }), back);
            // Also while the change is on its way, or people would lose what somebody turned back.
            let leaves = Now {
                flag,
                code: Code::Leaves,
                ..names()
            };
            assert_eq!(next(&leaves), back);
            assert!(back.is_wrong());
        }
    }

    #[test]
    fn other_work_of_the_task_comes_first() {
        let given = |code, newer_design| Now {
            code,
            newer_design,
            ..names()
        };
        assert_eq!(next(&given(Code::Busy, false)), Next::Stands(Why::Busy));
        assert_eq!(
            next(&given(Code::Names, true)),
            Next::Stands(Why::NewerDesign)
        );
        assert_eq!(next(&given(Code::Leaves, true)), Next::Stands(Why::Leaves));
    }

    /// Each of these alone keeps the button away.
    #[test]
    fn it_can_be_deleted_only_if_everything_is_known_and_right() {
        let live = [Runs::Yes, Runs::Yes];
        assert_eq!(next(&ready(&live)), Next::Asks(Ask::Delete));
        let stands = |given: Now<'_>| match next(&given) {
            Next::Stands(why) => why,
            other => panic!("{other:?}"),
        };
        let back = Runs::No { before: true };
        let not = Runs::No { before: false };
        for (places, why) in [
            ([Runs::Yes, not], Why::NotLive(1)),
            ([Runs::Yes, Runs::CannotTell], Why::CannotTellLive(1)),
            ([not, back], Why::TakenBack(1)),
            ([Runs::CannotTell, not], Why::NotLive(1)),
        ] {
            assert_eq!(stands(ready(&places)), why);
            // A word of the owner replaces no place that can be asked.
            let said = Now {
                said: true,
                ..ready(&places)
            };
            assert_eq!(stands(said), why);
        }
        let of = |reads| Now {
            reads,
            ..ready(&live)
        };
        assert_eq!(stands(of(Reads::Times(3.0))), Why::StillRead(3.0));
        assert_eq!(stands(of(Reads::Unknown)), Why::ReadsUnknown);
        assert_eq!(stands(of(Reads::Times(-1.0))), Why::ReadsUnknown);
        assert_eq!(next(&of(Reads::NobodyCounts)), Next::Asks(Ask::Delete));
        let unknown = Now {
            flag: Flag::Unknown,
            ..ready(&live)
        };
        assert_eq!(stands(unknown), Why::FlagUnknown);
        let unlinked = Now {
            link_ended: true,
            ..ready(&live)
        };
        assert_eq!(stands(unlinked), Why::LinkEnded);
        for can in [Can::NotOpenedHere, Can::NoWay] {
            let given = Now {
                can,
                ..ready(&live)
            };
            assert_eq!(next(&given), Next::Asks(Ask::DeleteThere));
        }
    }

    #[test]
    fn without_a_place_the_owner_says_it_once() {
        assert_eq!(next(&ready(&[])), Next::Asks(Ask::IsLive));
        let said = Now {
            said: true,
            ..ready(&[])
        };
        assert_eq!(next(&said), Next::Asks(Ask::Delete));
        // One that only an agent linked holds it and says no yes.
        let linked = |runs: &'static [Runs]| Now {
            confirmed: false,
            ..ready(runs)
        };
        assert_eq!(next(&linked(&[Runs::Yes])), Next::Asks(Ask::IsLive));
        let not = Next::Stands(Why::NotLive(0));
        assert_eq!(next(&linked(&[Runs::No { before: false }])), not);
        let said = Now {
            said: true,
            ..linked(&[Runs::Yes])
        };
        assert_eq!(next(&said), Next::Asks(Ask::Delete));
    }

    #[test]
    fn a_second_try_waits_until_the_first_can_be_seen() {
        let tried = |ended, ago| {
            next(&Now {
                tried: Some(Tried {
                    ended,
                    at: 20 * DAY - ago,
                }),
                ..ready(&[Runs::Yes])
            })
        };
        let again = Next::Asks(Ask::Delete);
        assert_eq!(tried(Ended::Running, 0), Next::Stands(Why::Deleting));
        assert_eq!(tried(Ended::Running, DAY), Next::Stands(Why::Deleting));
        for ended in [Ended::Did, Ended::Unsure] {
            assert_eq!(tried(ended, 0), Next::Stands(Why::Shows));
            assert_eq!(tried(ended, SHOWS), again);
            // The clock was set back since. By more than that it says nothing any more.
            assert_eq!(tried(ended, 1 - SHOWS), Next::Stands(Why::Shows));
            assert_eq!(tried(ended, -DAY), again);
        }
        assert_eq!(tried(Ended::Refused, 0), again);
    }

    #[test]
    fn a_flag_that_is_gone_ends_it_once_no_code_asks_for_it() {
        let gone = |code| Now {
            flag: Flag::Gone,
            code,
            ..ready(&[Runs::Yes])
        };
        assert_eq!(next(&gone(Code::Merged)), Next::Over);
        for (place, why) in [
            (Runs::No { before: false }, Why::NotLive(0)),
            (Runs::No { before: true }, Why::TakenBack(0)),
            (Runs::CannotTell, Why::CannotTellLive(0)),
        ] {
            let given = Now {
                places: &[place],
                ..gone(Code::Merged)
            };
            assert_eq!(next(&given), Next::Stands(why), "the old code runs on");
        }
        let nowhere = Now {
            places: &[],
            confirmed: false,
            ..gone(Code::Merged)
        };
        assert_eq!(next(&nowhere), Next::Asks(Ask::IsLive));
        assert_eq!(next(&gone(Code::Names)), Next::Asks(Ask::TakeOutGone));
        assert_eq!(next(&gone(Code::Busy)), Next::Stands(Why::Busy));
        assert_eq!(next(&gone(Code::Leaves)), Next::Stands(Why::Leaves));
    }

    #[test]
    fn a_flag_that_another_task_uses_stays() {
        let places = [Runs::Yes];
        let with = |others| {
            next(&Now {
                others,
                ..ready(&places)
            })
        };
        let goes = Next::Stands(Why::OtherTask(1));
        assert_eq!(with(&[Other::Stays, Other::Goes]), goes);
        let stays = Next::Asks(Ask::OtherTask(0));
        assert_eq!(with(&[Other::Stays, Other::Linked]), stays);
        let linked = Next::Asks(Ask::LinkedTask(0));
        assert_eq!(with(&[Other::Linked]), linked);
        for next in [goes, stays, linked] {
            assert!(next.may_keep(Code::Merged));
            assert!(!next.is_wrong());
        }
    }

    #[test]
    fn it_is_kept_only_while_nothing_takes_it_away() {
        for stays in [
            Next::Stands(Why::Waits(1)),
            Next::Asks(Ask::TakeOut),
            Next::Stands(Why::StillRead(1.0)),
            Next::Asks(Ask::Delete),
            // Then it means the code, which may go on asking for it.
            Next::Asks(Ask::TakeOutGone),
        ] {
            assert!(stays.may_keep(Code::Names), "{stays:?}");
            // Also if somebody turned it back since.
            assert!(!stays.may_keep(Code::Leaves), "{stays:?}");
        }
        for leaves in [
            Next::Stands(Why::Deleting),
            Next::Stands(Why::Shows),
            Next::Over,
        ] {
            assert!(!leaves.may_keep(Code::Merged), "{leaves:?}");
        }
    }
}
