use serde_json::Value as Json;

use super::*;

const BEGINS: &str = "```rollout";
const ENDS: &str = "```";
const BLOCK: &str = "flag: /home/kim/flags.json#menu\n\
    with: variant = new\n\
    needs: this change\n\
    runs in: https://github.com/cafe/shop/deployments/production\n\
    steps: 10% for 24 hours, 50% for 2 days, 100% for 1 day\n\
    watch: /home/kim/errors.jsonl, good up to 0.1, off from 0.2, at least 500\n\
    if a number turns bad: turn it off\n\
    off is enough: yes\n\
    clean up: 14 days after everyone has it";

const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 24 * HOUR;

fn schedule() -> Schedule {
    Schedule::read(BLOCK).unwrap()
}

/// At 10% since a day, and everything is good.
fn at() -> At {
    At {
        share: 10.0,
        since: NOW - DAY,
        read_to: NOW - DAY,
        off: false,
        next: false,
        asked_at: NOW - 60_000,
    }
}

fn good() -> Measured {
    Measured {
        highest: 0.05,
        lowest: 0.0,
        samples: 800.0,
        from: NOW - DAY,
        until: NOW,
    }
}

fn now(numbers: &[Option<Measured>]) -> Now<'_> {
    Now {
        now: NOW,
        at: at(),
        share: Some(10.0),
        as_agreed: true,
        live: &Live::Yes,
        numbers,
        hold: None,
        tried: None,
        off: Off::Agreed,
        logs: Logs::default(),
    }
}

fn tried(from: f64, to: f64, ended: Ended) -> Tried {
    Tried {
        from,
        to,
        ended,
        tries: 1,
        at: NOW - HOUR,
    }
}

#[test]
fn the_format_is_the_one_of_the_contract() {
    let cases = include_str!("../../../../contracts/rollout/cases.json");
    let cases: Json = serde_json::from_str(cases).unwrap();
    let text = |lines: &Json| {
        let lines = lines.as_array().unwrap().iter();
        lines
            .map(|line| line.as_str().unwrap())
            .collect::<Vec<_>>()
            .join("\n")
    };
    for one in cases["read"].as_array().unwrap() {
        let read = named(&text(&one["design"])).unwrap();
        let ways: Vec<_> = read.iter().map(Schedule::way).collect();
        assert_eq!(serde_json::json!(ways), one["ways"], "{}", one["why"]);
    }
    for one in cases["refused"].as_array().unwrap() {
        let said = named(&text(&one["design"])).unwrap_err();
        assert_eq!(said, one["says"].as_str().unwrap(), "{}", one["why"]);
    }
    // Whatever line is missing, nobody can approve it.
    let whole = BLOCK.lines().collect::<Vec<_>>();
    for (at, line) in whole
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.starts_with("with"))
    {
        let mut rest = whole.clone();
        rest.remove(at);
        let design = format!("# Menu\n\n{BEGINS}\n{}\n{ENDS}\n", rest.join("\n"));
        let name = line.split_once(':').unwrap().0;
        assert!(
            named(&design)
                .unwrap_err()
                .ends_with(&format!("does not say “{name}”."))
        );
    }
}

#[test]
fn it_goes_up_one_step_once_every_number_was_good_for_the_whole_time() {
    let (then, next) = next(&schedule(), &now(&[Some(good())]));
    assert_eq!(next, Next::Up(50.0));
    // Only a reading says that it is there.
    assert!(is(then.share, 10.0));
}

#[test]
fn what_is_unknown_old_or_little_holds_the_step() {
    let short = Measured {
        until: NOW - 60_000,
        ..good()
    };
    let old = Measured {
        until: NOW - FRESH - 1,
        ..good()
    };
    let few = Measured {
        samples: 499.0,
        ..good()
    };
    let late = Measured {
        from: NOW - HOUR,
        ..good()
    };
    let watching = Why::Watching {
        over: DAY - 60_000,
        of: DAY,
    };
    for (measured, why) in [
        (None, Why::NumberUnknown(0)),
        (Some(short), watching),
        (Some(old), Why::NumberUnknown(0)),
        (
            Some(few),
            Why::TooLittle {
                watch: 0,
                has: 499.0,
            },
        ),
        (Some(late), Why::Gap(0)),
    ] {
        let numbers = [measured];
        let (then, said) = next(&schedule(), &now(&numbers));
        assert_eq!(said, Next::Stands(why));
        if measured == Some(late) {
            assert_eq!((then.since, then.read_to), (NOW - HOUR, NOW - HOUR));
        } else {
            assert_eq!(then.since, at().since);
        }
    }
    // A source that nobody asked is not a good one.
    assert_eq!(
        next(&schedule(), &now(&[])).1,
        Next::Stands(Why::NumberUnknown(0))
    );
    // Many sources know the first number of a step only a little later.
    for (over, why) in [
        (FRESH, Why::Watching { over: 0, of: DAY }),
        (FRESH + 1, Why::NumberUnknown(0)),
    ] {
        let began = Now {
            at: At {
                since: NOW - over,
                read_to: NOW - over,
                ..at()
            },
            ..now(&[None])
        };
        assert_eq!(next(&schedule(), &began).1, Next::Stands(why));
    }
    let begins = Now {
        at: At { share: 0.0, ..at() },
        tried: Some(tried(0.0, 10.0, Ended::Did)),
        ..now(&[None])
    };
    assert_eq!(
        next(&schedule(), &begins).1,
        Next::Stands(Why::Watching { over: 0, of: DAY })
    );
}

#[test]
fn a_number_that_is_not_good_makes_the_time_begin_again() {
    let numbers = [Some(Measured {
        highest: 0.15,
        until: NOW - 1_000,
        ..good()
    })];
    let (then, said) = next(&schedule(), &now(&numbers));
    let bad = Crossed {
        watch: 0,
        value: 0.15,
    };
    assert_eq!(said, Next::Stands(Why::NotGood(bad)));
    // The next look asks from where this one knew, so nothing in between is lost.
    assert_eq!((then.since, then.read_to), (NOW, NOW - 1_000));
}

/// The numbers of the step before are read to their end, and count for nothing in this one but a limit.
#[test]
fn what_was_not_read_before_the_step_can_only_turn_it_off() {
    let began = At {
        since: NOW - DAY,
        read_to: NOW - DAY - HOUR,
        ..at()
    };
    let look = |highest, until| {
        let numbers = [Some(Measured {
            highest,
            until,
            from: began.read_to,
            ..good()
        })];
        let given = Now {
            at: began,
            ..now(&numbers)
        };
        next(&schedule(), &given)
    };
    let begins = Next::Stands(Why::Watching { over: 0, of: DAY });
    for highest in [0.05, 0.15] {
        let (then, said) = look(highest, NOW);
        assert_eq!(said, begins);
        assert_eq!((then.since, then.read_to), (NOW - DAY, NOW - DAY));
    }
    assert!(matches!(look(0.2, NOW).1, Next::Off(Some(_))));

    // A source that is behind when the step begins is asked for the rest later.
    let numbers = [Some(Measured {
        until: NOW - 60_000,
        ..good()
    })];
    let given = Now {
        share: Some(50.0),
        tried: Some(tried(10.0, 50.0, Ended::Did)),
        ..now(&numbers)
    };
    let (then, said) = next(&schedule(), &given);
    let begins = Next::Stands(Why::Watching {
        over: 0,
        of: 2 * DAY,
    });
    assert_eq!(said, begins);
    assert_eq!((then.since, then.read_to), (NOW, NOW - 60_000));
}

/// How much was measured is about the whole time that was asked for, also what is before a gap.
#[test]
fn what_was_measured_before_a_short_gap_does_not_count() {
    let began = At {
        since: NOW - DAY - FRESH,
        read_to: NOW - DAY - FRESH,
        ..at()
    };
    let numbers = [Some(good())];
    let given = Now {
        at: began,
        ..now(&numbers)
    };
    let (then, said) = next(&schedule(), &given);
    assert_eq!(said, Next::Stands(Why::Watching { over: DAY, of: DAY }));
    assert_eq!((then.since, then.read_to), (NOW - DAY, NOW - DAY));
    let few = [Some(Measured {
        samples: 499.0,
        ..good()
    })];
    let given = Now {
        at: then,
        ..now(&few)
    };
    let few = Why::TooLittle {
        watch: 0,
        has: 499.0,
    };
    assert_eq!(next(&schedule(), &given).1, Next::Stands(few));
    let given = Now {
        at: then,
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Up(50.0));
}

#[test]
fn a_flag_that_nobody_can_read_counts_as_open_after_a_move() {
    let bad = [Some(Measured {
        highest: 0.2,
        ..good()
    })];
    let closed = At { share: 0.0, ..at() };
    for (ended, share) in [
        (Ended::Did, 10.0),
        (Ended::Unsure, 10.0),
        (Ended::Refused, 0.0),
    ] {
        let given = Now {
            at: closed,
            share: None,
            tried: Some(tried(0.0, 10.0, ended)),
            ..now(&bad)
        };
        let (then, said) = next(&schedule(), &given);
        assert_eq!(matches!(said, Next::Off(Some(_))), share > 0.0, "{said:?}");
        assert_eq!((then.share, then.off), (share, share > 0.0));
    }
}

#[test]
fn a_crossed_limit_turns_it_off_whatever_else_holds_it() {
    let numbers = [Some(Measured {
        highest: 0.2,
        ..good()
    })];
    let bad = Some(Crossed {
        watch: 0,
        value: 0.2,
    });
    let holds = [
        None,
        Some(Hold::Owner),
        Some(Hold::Project),
        Some(Hold::NewerDesign),
        Some(Hold::TaskIsOver),
        Some(Hold::KindChanged),
        Some(Hold::LinkEnded),
        Some(Hold::NeedsPerson),
    ];
    for hold in holds {
        for (share, live) in [
            (Some(10.0), &Live::Yes),
            (Some(70.0), &Live::NotMerged),
            (None, &Live::Yes),
        ] {
            let given = Now {
                hold,
                share,
                live,
                ..now(&numbers)
            };
            let (then, said) = next(&schedule(), &given);
            assert_eq!(said, Next::Off(bad), "{hold:?} {share:?}");
            assert!(then.off);
        }
    }
    // And however good everything is, none of them lets it go up. The last one asks instead.
    let still = |hold: &Hold| *hold != Hold::NeedsPerson;
    for hold in holds.into_iter().flatten().filter(still) {
        let numbers = [Some(good())];
        let given = Now {
            hold: Some(hold),
            ..now(&numbers)
        };
        let (then, said) = next(&schedule(), &given);
        assert_eq!(said, Next::Stands(Why::Hold(hold)));
        assert_eq!(then.since, NOW, "its time begins again");
    }
    // Nobody has it, so the number is not its fault.
    let given = Now {
        share: Some(0.0),
        at: At { share: 0.0, ..at() },
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Up(10.0));
}

#[test]
fn where_a_person_opens_flags_each_step_asks_once() {
    let numbers = [Some(good())];
    let held = Now {
        hold: Some(Hold::NeedsPerson),
        ..now(&numbers)
    };
    let first = Now {
        share: Some(0.0),
        at: At { share: 0.0, ..at() },
        ..held.clone()
    };
    for (given, step) in [(first, 10.0), (held.clone(), 50.0)] {
        let (then, said) = next(&schedule(), &given);
        assert_eq!(said, Next::Asks(Ask::NextStep(step)));
        // The same question stays, and only a tap opens this step.
        let given = Now { at: then, ..given };
        assert_eq!(next(&schedule(), &given).1, said);
        let yes = Now {
            at: At { next: true, ..then },
            ..given
        };
        assert_eq!(next(&schedule(), &yes).1, Next::Up(step));
        // Once it is there, the next step is another question.
        let there = Now {
            share: Some(step),
            tried: Some(tried(given.at.share, step, Ended::Did)),
            ..yes
        };
        assert!(!next(&schedule(), &there).0.next);
    }
    // Something was not good since the tap.
    let worse = [Some(Measured {
        highest: 0.15,
        ..good()
    })];
    let given = Now {
        at: At { next: true, ..at() },
        numbers: &worse,
        ..held
    };
    let (then, said) = next(&schedule(), &given);
    assert!(matches!(said, Next::Stands(Why::NotGood(_))), "{said:?}");
    assert!(!then.next);
}

/// The owner agreed to what turned it off then. Another program can do anything.
#[test]
fn what_turns_it_off_is_what_the_owner_agreed_to() {
    let numbers = [Some(Measured {
        highest: 0.2,
        ..good()
    })];
    let bad = Some(Crossed {
        watch: 0,
        value: 0.2,
    });
    for (off, ask) in [
        (Off::Changed, Ask::MayTurnOff(bad)),
        (Off::Impossible, Ask::CannotTurnOff(bad)),
    ] {
        for share in [Some(10.0), None] {
            let given = Now {
                off,
                share,
                hold: Some(Hold::KindChanged),
                ..now(&numbers)
            };
            let (then, said) = next(&schedule(), &given);
            assert_eq!((said, then.off), (Next::Asks(ask.clone()), true));
            // The same question stays until somebody did it.
            let given = Now { at: then, ..given };
            assert_eq!(next(&schedule(), &given).1, Next::Asks(ask.clone()));
            let given = Now {
                off: Off::Agreed,
                ..given
            };
            assert_eq!(next(&schedule(), &given).1, Next::Off(bad));
        }
    }
    let given = Now {
        share: None,
        off: Off::Impossible,
        hold: Some(Hold::KindChanged),
        ..now(&[])
    };
    let held = Next::Stands(Why::Hold(Hold::KindChanged));
    assert_eq!(next(&schedule(), &given).1, held);
}

/// Whoever reads the design would believe that Orchard has a schedule.
#[test]
fn nothing_that_looks_like_a_schedule_is_passed_over() {
    let whole = format!("# Menu\n\n{BEGINS}\n{BLOCK}\n{ENDS}\n");
    assert_eq!(named(&whole).map(|all| all.len()), Ok(1));
    for line in ["\r", "\r\n", "\u{2028}", "\u{2029}"] {
        assert_eq!(named(&whole.replace('\n', line)), named(&whole), "{line:?}");
    }
    for begins in [
        "1. ```rollout",
        "  2) ```rollout",
        "```rollout:",
        "```rollout-plan",
        "```yaml rollout",
        "~~~~ Rollout",
        "```",
        "",
    ] {
        let design = whole.replace(BEGINS, begins);
        assert!(named(&design).is_err(), "{begins}");
    }
    for other in [
        "```ts rolloutPlan.ts",
        "The steps: 10% first, then all.",
        "steps: read it",
    ] {
        assert_eq!(named(other), Ok(vec![]), "{other}");
    }
}

#[test]
fn only_the_owner_lets_it_go_up_again() {
    let numbers = [Some(good())];
    let off = At { off: true, ..at() };
    // It is not off before somebody saw that.
    let (then, said) = next(
        &schedule(),
        &Now {
            at: off,
            ..now(&numbers)
        },
    );
    assert_eq!((said, then.off), (Next::Off(None), true));
    let given = Now {
        at: off,
        share: None,
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Off(None));
    let given = Now {
        at: off,
        share: Some(0.0),
        ..now(&numbers)
    };
    let (then, said) = next(&schedule(), &given);
    assert_eq!(said, Next::Asks(Ask::Again(10.0)));
    assert_eq!((then.share, then.off, then.read_to), (0.0, true, NOW));
    // Somebody opens it by hand after that. Nobody turns that off without a reason.
    let given = Now {
        at: then,
        share: Some(20.0),
        ..now(&numbers)
    };
    assert_eq!(
        next(&schedule(), &given).1,
        Next::Asks(Ask::MovedByHand(20.0))
    );
    let bad = [Some(Measured {
        highest: 9.0,
        ..good()
    })];
    let given = Now {
        at: then,
        share: Some(20.0),
        ..now(&bad)
    };
    let (then, said) = next(&schedule(), &given);
    assert!(matches!(said, Next::Off(Some(_))));
    assert!(is(then.share, 20.0));
}

#[test]
fn turning_off_is_tried_again_with_growing_pauses() {
    let numbers = [Some(good())];
    let off = At { off: true, ..at() };
    for (tries, pause) in [(1, 1), (2, 5), (3, 15), (4, 60), (9, 60)] {
        for ended in [Ended::Refused, Ended::Unsure, Ended::Did] {
            let at_ = |ago: i64| Tried {
                tries,
                at: NOW - ago * 60_000,
                ..tried(10.0, 0.0, ended)
            };
            let given = |ago| Now {
                at: off,
                tried: Some(at_(ago)),
                ..now(&numbers)
            };
            assert_eq!(next(&schedule(), &given(pause)).1, Next::Off(None));
            let waits = Next::Stands(Why::TriesAt(NOW + 60_000));
            assert_eq!(next(&schedule(), &given(pause - 1)).1, waits);
        }
    }
    // The clock went back by a year.
    let late = Tried {
        at: NOW + 365 * DAY,
        ..tried(10.0, 0.0, Ended::Refused)
    };
    let given = Now {
        at: off,
        tried: Some(late),
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Off(None));
}

#[test]
fn only_a_reading_says_that_it_moved() {
    let numbers = [Some(good())];
    let with = |share, tried| Now {
        share: Some(share),
        tried: Some(tried),
        ..now(&numbers)
    };
    for ended in [Ended::Did, Ended::Refused, Ended::Unsure] {
        let (then, said) = next(&schedule(), &with(50.0, tried(10.0, 50.0, ended)));
        assert_eq!((then.share, then.since, then.read_to), (50.0, NOW, NOW));
        assert!(
            matches!(said, Next::Stands(Why::Watching { .. })),
            "{said:?}"
        );
    }
    let said = |tried| next(&schedule(), &with(10.0, tried)).1;
    assert_eq!(
        said(tried(10.0, 50.0, Ended::Running)),
        Next::Stands(Why::Moving)
    );
    assert_eq!(
        said(tried(10.0, 50.0, Ended::Unsure)),
        Next::Asks(Ask::Unsure)
    );
    assert_eq!(said(tried(10.0, 50.0, Ended::Did)), Next::Asks(Ask::Unsure));
    assert_eq!(said(tried(10.0, 50.0, Ended::Refused)), Next::Up(50.0));
    let just = |ended| Tried {
        at: NOW,
        ..tried(10.0, 50.0, ended)
    };
    assert_eq!(said(just(Ended::Did)), Next::Stands(Why::Moving));
    assert_eq!(
        said(just(Ended::Refused)),
        Next::Stands(Why::TriesAt(NOW + 60_000))
    );
    let often = Tried {
        tries: MOST_TRIES,
        ..tried(10.0, 50.0, Ended::Refused)
    };
    assert_eq!(said(often), Next::Asks(Ask::CannotMove));
}

#[test]
fn a_move_by_hand_stands_still_and_asks() {
    let numbers = [Some(good())];
    for share in [0.0, 9.0, 50.0, 100.0] {
        let given = Now {
            share: Some(share),
            ..now(&numbers)
        };
        let (then, said) = next(&schedule(), &given);
        assert_eq!(said, Next::Asks(Ask::MovedByHand(share)));
        assert_eq!((then.share, then.since), (10.0, NOW));
    }
    let given = Now {
        as_agreed: false,
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Asks(Ask::ChangedByHand));
    // Its rule says no share any more. That is another thing than a flag that nobody can read.
    let given = Now {
        as_agreed: false,
        share: None,
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Asks(Ask::ChangedByHand));
    let given = Now {
        share: None,
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Stands(Why::FlagUnknown));
    // One that is off gives nobody anything, whatever is prepared in it.
    let at = At { share: 0.0, ..at() };
    let given = Now {
        as_agreed: false,
        share: Some(0.0),
        at,
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Up(10.0));
}

#[test]
fn it_goes_nowhere_unless_its_change_runs() {
    let numbers = [Some(good())];
    let says = || "Deployment 7 does not have it.".to_owned();
    for (live, said) in [
        (Live::NotMerged, Next::Stands(Why::NotMerged)),
        (Live::Not(says()), Next::Stands(Why::NotLive(says()))),
        (
            Live::CannotTell(says()),
            Next::Stands(Why::CannotTellLive(says())),
        ),
        (
            Live::OwnerSays("c1".into()),
            Next::Asks(Ask::IsLive("c1".into())),
        ),
    ] {
        for share in [0.0, 10.0] {
            let at = At { share, ..at() };
            let given = Now {
                at,
                share: Some(share),
                live: &live,
                ..now(&numbers)
            };
            let (then, found) = next(&schedule(), &given);
            assert_eq!(found, said);
            let mut ask_me = schedule();
            ask_me.runs_in = None;
            assert!(matches!(
                after_pause(&ask_me, &given, false),
                Err(PauseStop::Owner)
            ));
            let retry = Now {
                tried: Some(Tried {
                    at: NOW,
                    ..tried(
                        share,
                        if share == 0.0 { 10.0 } else { 50.0 },
                        Ended::Refused,
                    )
                }),
                ..given
            };
            assert!(matches!(
                next(&ask_me, &retry).1,
                Next::Stands(Why::TriesAt(_))
            ));
            assert!(matches!(
                after_pause(&ask_me, &retry, false),
                Err(PauseStop::Owner)
            ));
            for reading in [&given, &retry] {
                let stop = after_pause(&ask_me, reading, true);
                if matches!(live, Live::OwnerSays(_)) {
                    assert!(matches!(stop, Err(PauseStop::Owner)));
                } else {
                    assert!(matches!(stop, Err(PauseStop::Unchecked)));
                }
            }
            // It was not there, so the time until now does not count.
            assert_eq!((then.share, then.since), (share, NOW));
        }
    }
}

#[test]
fn a_clock_that_went_back_makes_the_time_begin_again() {
    let numbers = [Some(good())];
    let at = At {
        asked_at: NOW + HOUR,
        since: NOW - DAY,
        ..at()
    };
    let (then, said) = next(
        &schedule(),
        &Now {
            at,
            ..now(&numbers)
        },
    );
    assert_eq!(said, Next::Stands(Why::ClockWentBack));
    assert_eq!((then.since, then.asked_at), (NOW, NOW));
    // A correction by some seconds is none.
    let at = At {
        asked_at: NOW + 5_000,
        ..at
    };
    assert_eq!(
        next(
            &schedule(),
            &Now {
                at,
                ..now(&numbers)
            }
        )
        .1,
        Next::Up(50.0)
    );
}

#[test]
fn a_clock_that_jumped_ahead_moves_nothing() {
    // It says that a day is over, and the source knows only the first minute of it.
    let numbers = [Some(Measured {
        from: NOW - DAY,
        until: NOW - DAY + 60_000,
        ..good()
    })];
    assert_eq!(
        next(&schedule(), &now(&numbers)).1,
        Next::Stands(Why::NumberUnknown(0))
    );
}

#[test]
fn after_a_long_sleep_there_is_one_step_and_not_two() {
    let week = At {
        since: NOW - 7 * DAY,
        read_to: NOW - 7 * DAY,
        asked_at: NOW - 7 * DAY,
        ..at()
    };
    let numbers = [Some(Measured {
        from: NOW - 7 * DAY,
        ..good()
    })];
    let given = Now {
        at: week,
        ..now(&numbers)
    };
    let (_, said) = next(&schedule(), &given);
    assert_eq!(said, Next::Up(50.0));
    let moved = Now {
        share: Some(50.0),
        tried: Some(tried(10.0, 50.0, Ended::Did)),
        ..given
    };
    let (then, said) = next(&schedule(), &moved);
    assert_eq!((then.share, then.since), (50.0, NOW));
    assert!(matches!(said, Next::Stands(_)), "{said:?}");
}

#[test]
fn without_a_number_the_owner_lets_each_step_come() {
    let ask = BLOCK.replace(
        "watch: /home/kim/errors.jsonl, good up to 0.1, off from 0.2, at least 500",
        "watch: ask me",
    );
    let schedule = Schedule::read(&ask).unwrap();
    assert_eq!(
        next(&schedule, &now(&[])).1,
        Next::Asks(Ask::NextStep(50.0))
    );
    let yes = At { next: true, ..at() };
    assert_eq!(
        next(
            &schedule,
            &Now {
                at: yes,
                ..now(&[])
            }
        )
        .1,
        Next::Up(50.0)
    );
    // Their yes is for one step.
    let tried = Some(tried(10.0, 50.0, Ended::Did));
    let (then, _) = next(
        &schedule,
        &Now {
            at: yes,
            share: Some(50.0),
            tried,
            ..now(&[])
        },
    );
    assert!(!then.next);
    // And it does not shorten the step.
    let early = At {
        since: NOW - HOUR,
        ..yes
    };
    let watching = Why::Watching {
        over: HOUR,
        of: DAY,
    };
    assert_eq!(
        next(
            &schedule,
            &Now {
                at: early,
                ..now(&[])
            }
        )
        .1,
        Next::Stands(watching)
    );
}

#[test]
fn it_is_done_after_the_time_of_the_last_step() {
    let last = At {
        share: 100.0,
        ..at()
    };
    let numbers = [Some(good())];
    let given = Now {
        at: last,
        share: Some(100.0),
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Done);
    let early = [Some(Measured {
        until: NOW - 60_000,
        ..good()
    })];
    let given = Now {
        at: last,
        share: Some(100.0),
        ..now(&early)
    };
    assert!(matches!(
        next(&schedule(), &given).1,
        Next::Stands(Why::Watching { .. })
    ));
}

#[test]
fn a_share_between_two_steps_goes_on_with_the_next_one() {
    let numbers = [Some(good())];
    let at = At {
        share: 30.0,
        ..at()
    };
    let given = Now {
        at,
        share: Some(30.0),
        ..now(&numbers)
    };
    assert_eq!(next(&schedule(), &given).1, Next::Up(50.0));
}

#[test]
fn a_number_can_be_worse_when_it_is_lower() {
    let speed = BLOCK.replace(
        "good up to 0.1, off from 0.2",
        "good from 99.5, off below 99",
    );
    let schedule = Schedule::read(&speed).unwrap();
    let said = |lowest| {
        let numbers = [Some(Measured {
            highest: 100.0,
            lowest,
            ..good()
        })];
        next(&schedule, &now(&numbers)).1
    };
    assert_eq!(said(99.5), Next::Up(50.0));
    assert!(matches!(said(99.0), Next::Stands(Why::NotGood(_))));
    assert!(matches!(said(98.9), Next::Off(Some(_))));
}

/// An agent reads a log before each step, twice at most, and the owner is asked after 2 hours.
fn with_logs(numbers: bool) -> Schedule {
    let watch = BLOCK.lines().find(|line| line.starts_with(WATCH)).unwrap();
    let logs = "logs: /work/shop.log, at most 2 reads, ask me after 2 hours";
    let watched = match numbers {
        true => format!("{watch}\n{logs}"),
        false => format!("watch: ask me\n{logs}"),
    };
    Schedule::read(&BLOCK.replace(watch, &watched)).unwrap()
}

fn read(says: Says) -> Logs {
    Logs {
        found: false,
        last: Some(Read {
            says,
            until: NOW - 60_000,
            at: NOW - 1,
            tries: 1,
        }),
        waits_since: Some(NOW - HOUR),
        left: 1,
    }
}

fn unasked(left: i64) -> Logs {
    Logs {
        left,
        ..Logs::default()
    }
}

fn with(schedule: &Schedule, logs: Logs) -> Next {
    let numbers = [Some(good())];
    let given = Now {
        logs,
        ..now(&numbers)
    };
    next(schedule, &given).1
}

#[test]
fn only_a_clear_word_about_the_logs_lets_it_go_up() {
    let schedule = with_logs(true);
    let asks_at = NOW + HOUR;
    let unknown = Next::Stands(Why::LogsUnknown(asks_at));
    for (logs, said) in [
        (unasked(2), Next::Reads(50.0)),
        (read(Says::Reads), Next::Stands(Why::LogsAreRead)),
        (read(Says::Clear), Next::Up(50.0)),
        (read(Says::Found), Next::Asks(Ask::LogsFound(50.0))),
        (read(Says::CannotTell), unknown.clone()),
        (unasked(0), Next::Stands(Why::LogsUnknown(NOW + 2 * HOUR))),
    ] {
        assert_eq!(with(&schedule, logs), said, "{logs:?}");
    }
    // What a log says is asked only where nothing else holds it.
    let numbers = [Some(Measured {
        samples: 1.0,
        ..good()
    })];
    let few = Now {
        logs: unasked(2),
        ..now(&numbers)
    };
    let said = next(&schedule, &few).1;
    assert!(matches!(said, Next::Stands(Why::TooLittle { .. })));
    assert_eq!(with(&self::schedule(), unasked(2)), Next::Up(50.0));
}

#[test]
fn what_an_agent_found_holds_it_until_the_owner_answers() {
    let found = |last: Logs| Logs {
        found: true,
        ..last
    };
    let asks = Next::Asks(Ask::LogsFound(50.0));
    for last in [unasked(2), read(Says::Clear)] {
        assert_eq!(with(&with_logs(true), found(last)), asks, "{last:?}");
    }
    assert_eq!(with(&schedule(), found(unasked(0))), asks, "without a log");
    let numbers = [Some(good())];
    let mut given = now(&numbers);
    given.logs = found(unasked(2));
    given.at.next = true;
    assert_eq!(next(&schedule(), &given).1, Next::Up(50.0));
}

#[test]
fn the_logs_never_delay_off() {
    let bad = [Some(Measured {
        highest: 0.3,
        ..good()
    })];
    for says in [Says::Reads, Says::Clear, Says::Found, Says::CannotTell] {
        let given = Now {
            logs: read(says),
            ..now(&bad)
        };
        let (at, said) = next(&with_logs(true), &given);
        assert!(at.off && matches!(said, Next::Off(Some(_))), "{says:?}");
    }
}

#[test]
fn nobody_reads_logs_before_the_first_step() {
    let first = Now {
        at: At::given(0.0, NOW),
        share: Some(0.0),
        logs: unasked(2),
        ..now(&[])
    };
    assert_eq!(next(&with_logs(true), &first).1, Next::Up(10.0));
}

#[test]
fn what_nobody_could_say_is_tried_again_and_then_the_owner_is_asked() {
    let schedule = with_logs(true);
    let failed = |tries, ago, waits, left| Logs {
        found: false,
        last: Some(Read {
            says: Says::CannotTell,
            until: NOW - ago,
            at: NOW - ago,
            tries,
        }),
        waits_since: Some(NOW - waits),
        left,
    };
    let minute = 60_000;
    let said = |logs| with(&schedule, logs);
    let waits = Next::Stands(Why::LogsUnknown(NOW + HOUR));
    assert_eq!(said(failed(1, minute, HOUR, 1)), Next::Reads(50.0));
    assert_eq!(
        said(failed(2, minute, HOUR, 1)),
        waits,
        "each pause is longer"
    );
    assert_eq!(said(failed(1, minute, HOUR, 0)), waits, "no start is left");
    let asks = Next::Asks(Ask::LogsUnknown(50.0));
    assert_eq!(
        said(failed(1, minute, 2 * HOUR, 1)),
        asks,
        "nothing starts then"
    );
    assert_eq!(said(failed(1, minute, 2 * HOUR, 0)), asks);
    // One that found something is not asked again until it answers something else.
    let found = Logs {
        waits_since: Some(NOW - 3 * HOUR),
        ..read(Says::Found)
    };
    assert_eq!(said(found), Next::Asks(Ask::LogsFound(50.0)));
}

#[test]
fn a_clear_word_is_about_the_time_that_was_read() {
    let clear = |until| Logs {
        found: false,
        last: Some(Read {
            says: Says::Clear,
            until,
            at: until,
            tries: 0,
        }),
        waits_since: Some(NOW - HOUR),
        left: 1,
    };
    let schedule = with_logs(true);
    assert_eq!(with(&schedule, clear(NOW - LOGS_COUNT)), Next::Up(50.0));
    let old = NOW - LOGS_COUNT - 1;
    assert_eq!(with(&schedule, clear(old)), Next::Reads(50.0));
    assert_eq!(with(&schedule, clear(NOW + 1)), Next::Reads(50.0));
    // Without a number the owner decides, and nothing starts again and again until they do.
    let asks = Next::Asks(Ask::NextStep(50.0));
    assert_eq!(with(&with_logs(false), clear(old)), asks);
    let numbers = [Some(good())];
    let mut given = Now {
        hold: Some(Hold::NeedsPerson),
        logs: clear(old),
        ..now(&numbers)
    };
    assert_eq!(next(&schedule, &given).1, asks);
    given.hold = None;
    assert_eq!(next(&schedule, &given).1, Next::Reads(50.0));
}

#[test]
fn a_yes_in_spite_of_the_logs_is_over_once_the_time_begins_again() {
    let schedule = with_logs(true);
    let numbers = [Some(good())];
    let yes = |logs| Now {
        at: At { next: true, ..at() },
        logs,
        ..now(&numbers)
    };
    for says in [Says::Found, Says::CannotTell] {
        assert_eq!(next(&schedule, &yes(read(says))).1, Next::Up(50.0));
    }
    let bad = [Some(Measured {
        highest: 0.15,
        ..good()
    })];
    let gap = [Some(Measured {
        from: NOW - HOUR,
        ..good()
    })];
    let given = yes(read(Says::Found));
    for (what, given) in [
        (
            "a number",
            Now {
                numbers: &bad,
                ..given.clone()
            },
        ),
        (
            "a gap",
            Now {
                numbers: &gap,
                ..given.clone()
            },
        ),
        (
            "a pause",
            Now {
                hold: Some(Hold::Owner),
                ..given.clone()
            },
        ),
        (
            "a clock",
            Now {
                now: NOW - DAY,
                ..given.clone()
            },
        ),
    ] {
        assert!(!next(&schedule, &given).0.next, "{what}");
    }
}

#[test]
fn each_number_has_one_allowance_even_when_the_step_begins_again() {
    let mut last = Measured {
        highest: 0.0,
        lowest: 0.0,
        samples: 1.0,
        from: 0,
        until: 1,
    };
    let start = last_report(None, None, 1);
    assert_eq!(start, 1);
    assert!(!overdue(start, FRESH + 1));
    let late = FRESH + 2;
    assert!(overdue(last_report(Some(start), None, late), late));
    assert!(overdue(
        last_report(Some(start), Some(Measurement::Values(last)), late),
        late
    ));
    last.until = late;
    for fresh in [Measurement::Values(last), Measurement::EmptyUntil(late)] {
        let heard = last_report(Some(start), Some(fresh), late);
        assert_eq!(heard, late);
        assert!(!overdue(heard, late));
        assert_eq!(
            last_report(Some(heard), Some(Measurement::EmptyUntil(1)), late),
            late
        );
    }
    assert_eq!(last_report(Some(start), None, 0), 0);
}

#[test]
fn a_flag_needs_the_named_changes_and_everything_they_stand_on() {
    let change = |name: &str, on: &str| {
        format!("\n```change\nname: {name}\ntitle: Same title\nstands on: {on}\n```\n")
    };
    let first = change("data", "nothing");
    let all = first.clone()
        + &change("api", "data")
        + &change("page", "api")
        + &change("help", "nothing");
    let plan = |changes: &str, needs: &str| {
        named(&format!(
            "{changes}\n{BEGINS}\n{}\n{ENDS}",
            BLOCK.replace(THIS_CHANGE, needs)
        ))
    };
    assert_eq!(
        plan(&all, "page, data").unwrap()[0].needs,
        ["data", "api", "page"]
    );
    assert_eq!(
        plan(&all, "help, api").unwrap()[0].needs,
        ["data", "api", "help"]
    );
    assert_eq!(plan(&first, THIS_CHANGE).unwrap()[0].needs, [THIS_CHANGE]);
    assert_eq!(plan(&first, "data").unwrap()[0].needs, ["data"]);
    for wrong in [THIS_CHANGE, "other", "page, other"] {
        let why = plan(&all, wrong).unwrap_err();
        assert!(why.contains("data, api, page, help"), "{why}");
    }
    for wrong in ["page, page", "page,", "page, this change", ",page"] {
        assert!(plan(&all, wrong).is_err(), "{wrong}");
    }
    assert!(plan("", "page").is_err());
    let old = format!("{all}\n{BEGINS}\n{BLOCK}\n{ENDS}");
    assert_eq!(approved(&old).unwrap()[0].needs, [THIS_CHANGE]);
}
