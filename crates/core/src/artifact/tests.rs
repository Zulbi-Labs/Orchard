use serde_json::Value as Json;

use super::*;
use crate::request::in_the_way;

const NEWS: &str = include_str!("../../../../contracts/artifact/news.json");

fn value(json: &Json) -> Value {
    match json {
        Json::Bool(yes) => Value::YesNo(*yes),
        Json::Number(n) => Value::Number(n.as_f64().unwrap()),
        text => Value::Text(text.as_str().unwrap().into()),
    }
}

fn text(json: &Json) -> String {
    json.as_str().unwrap().into()
}

fn values(json: &Json) -> Values {
    let all = json.as_object().into_iter().flatten();
    all.map(|(name, one)| (name.clone(), value(one))).collect()
}

fn field(json: &Json) -> Field {
    Field {
        name: text(&json["name"]),
        of: match json["type"].as_str().unwrap() {
            "number" => Type::Number,
            "choice" => Type::Choice,
            _ => Type::Text,
        },
        per_version: json["perVersion"] == true,
    }
}

fn event(json: &Json) -> Event {
    let when = &json["when"];
    let name = || text(&when["field"]);
    Event {
        name: text(&json["name"]),
        when: match when {
            when if when["entry"].is_string() => When::Entry(text(&when["entry"])),
            when if when["changes"] == true => When::Changes(name()),
            when if when["risesTo"].is_number() => {
                When::RisesTo(name(), when["risesTo"].as_f64().unwrap())
            }
            when if when["fallsTo"].is_number() => {
                When::FallsTo(name(), when["fallsTo"].as_f64().unwrap())
            }
            when => When::Becomes(name(), value(&when["becomes"])),
        },
    }
}

fn reading(json: &Json) -> Reading {
    let entries = json["entries"].as_object().into_iter().flatten();
    Reading {
        version: text(&json["version"]),
        source_at: json["changedAt"].as_i64(),
        fields: values(&json["fields"]),
        entries: entries
            .map(|(id, one)| Entry {
                id: id.clone(),
                sort: one["sort"].as_str().unwrap_or("comment").into(),
                text: one
                    .as_str()
                    .unwrap_or(one["text"].as_str().unwrap_or(""))
                    .into(),
                about: one["about"].as_str().map(Into::into),
            })
            .collect(),
        more: json["more"] == true,
    }
}

fn in_words(news: &News) -> String {
    let mut words = vec![news.event.clone()];
    if let Some(entry) = &news.entry {
        words.push(entry.id.clone());
        words.extend(entry.edited.then(|| "edited".into()));
        words.extend(entry.older.then(|| "older".into()));
    }
    words.extend((!news.closed).then(|| "held".into()));
    words.join(" ")
}

#[test]
fn two_looks_make_the_news_that_the_contract_says() {
    let all: Json = serde_json::from_str(NEWS).unwrap();
    let list = |of: &str| all[of].as_array().unwrap().clone();
    let fields: Vec<_> = list("fields").iter().map(field).collect();
    let events: Vec<_> = list("events").iter().map(event).collect();
    for case in list("cases") {
        let mut known: Option<Known> = None;
        let mut news = vec![];
        for look in case["looks"].as_array().unwrap() {
            let (now, anew) = (reading(look), look["newStart"] == true);
            if !anew && (known.as_ref()).is_some_and(|known| known.may_be_after(&now)) {
                news = vec![];
                continue;
            }
            let (next, brought) = Known::compare(known.as_ref(), anew, &fields, &events, &now);
            (known, news) = (Some(next), brought);
        }
        let said: Vec<_> = news.iter().map(in_words).collect();
        let wanted: Vec<_> = case["news"].as_array().unwrap().iter().map(text).collect();
        assert_eq!(said, wanted, "{}", case["why"]);
    }
}

#[test]
fn a_wait_ends_when_it_gets_quiet_and_five_minutes_after_the_first_news_at_the_latest() {
    const NEVER: i64 = i64::MAX;
    for (first, last, until, ends) in [
        (0, 0, NEVER, 30_000),
        (0, 20_000, NEVER, 50_000),
        (0, 269_000, NEVER, 299_000),
        (0, 299_000, NEVER, 300_000),
        (0, 3_000_000, NEVER, 300_000),
        (0, 20_000, 40_000, 40_000),
        (0, 20_000, 60_000, 50_000),
    ] {
        assert_eq!(ends_at(first, last, until), ends, "{first} {last} {until}");
    }
}

#[test]
fn a_wait_whose_end_is_further_away_than_the_quiet_time_is_over() {
    for (now, ended) in [
        (100_000, true),
        (99_999, false),
        (70_000, false),
        (69_999, true),
    ] {
        assert_eq!(has_ended(100_000, now), ended, "{now}");
    }
}

fn number(n: f64) -> Value {
    Value::Number(n)
}

fn word(word: &str) -> Value {
    Value::Text(word.into())
}

fn of<const N: usize>(all: [(&str, Value); N]) -> Values {
    all.map(|(name, value)| (name.to_owned(), value)).into()
}

/// One step up, if the test passed.
fn steps(who: Who, every_hours: Option<i64>) -> Choice {
    Choice {
        who,
        conditions: vec![Condition {
            of: Of::Field("test".into()),
            test: Test::Is(word("passed")),
        }],
        input: [(
            "percent".to_owned(),
            Limit::Step {
                from: "percent".into(),
                step: 10.0,
                at_least: None,
                at_most: Some(50.0),
            },
        )]
        .into(),
        every_hours,
        ready: None,
        again: None,
    }
}

const GOOD: Standing = Standing {
    confirmed: true,
    ends_draft: false,
    drafted: Drafted::No,
    merging: Merging::Free,
    paused: false,
    rests: false,
    unplaced: false,
    acted_on_version: false,
    same_grounds: false,
    last_ago: None,
    in_a_row: 0,
    interrupted: None,
    last: None,
    at_work: false,
};

#[test]
fn by_itself_it_goes_once_for_a_version_and_only_if_all_is_known() {
    let now = of([("test", word("passed")), ("percent", number(20.0))]);
    let rule = steps(Who::ByItself, None);
    let asks =
        |now: &Values, standing| rule.allows(Asker::Orchard, &Values::new(), now, standing, None);
    assert_eq!(asks(&now, GOOD), Ok(of([("percent", number(30.0))])));
    let without = |name: &str| {
        let mut now = now.clone();
        now.remove(name);
        now
    };
    assert_eq!(asks(&without("test"), GOOD), Err(No::Condition(0)));
    assert_eq!(
        asks(&without("percent"), GOOD),
        Err(No::Input("percent".into()))
    );
    let failed = of([("test", word("failed")), ("percent", number(20.0))]);
    assert_eq!(asks(&failed, GOOD), Err(No::Condition(0)));
    let full = of([("test", word("passed")), ("percent", number(50.0))]);
    assert_eq!(asks(&full, GOOD), Err(No::NothingLeft));
    let past = of([("test", word("passed")), ("percent", number(80.0))]);
    assert_eq!(
        asks(&past, GOOD),
        Err(No::NothingLeft),
        "it takes nothing back"
    );
    for (standing, no) in [
        (
            Standing {
                confirmed: false,
                ..GOOD
            },
            No::NotConfirmed,
        ),
        (
            Standing {
                paused: true,
                ..GOOD
            },
            No::Paused,
        ),
        (
            Standing {
                merging: Merging::Held,
                ..GOOD
            },
            No::Merging(Merging::Held),
        ),
        (
            Standing {
                merging: Merging::Unreviewed,
                ..GOOD
            },
            No::Merging(Merging::Unreviewed),
        ),
        (
            Standing {
                merging: Merging::NeedsApproval,
                ..GOOD
            },
            No::Merging(Merging::NeedsApproval),
        ),
        (
            Standing {
                rests: true,
                ..GOOD
            },
            No::Rests,
        ),
        (
            Standing {
                unplaced: true,
                ..GOOD
            },
            No::Unplaced,
        ),
        (
            Standing {
                acted_on_version: true,
                ..GOOD
            },
            No::Already,
        ),
        (
            Standing {
                same_grounds: true,
                ..GOOD
            },
            No::Already,
        ),
        (
            Standing {
                in_a_row: IN_A_ROW,
                ..GOOD
            },
            No::TooOften,
        ),
    ] {
        assert_eq!(asks(&now, standing), Err(no), "{standing:?}");
    }
    assert!(
        asks(
            &now,
            Standing {
                in_a_row: IN_A_ROW - 1,
                ..GOOD
            }
        )
        .is_ok()
    );
}

#[test]
fn nobody_acts_without_a_tap_at_a_draft_or_before_the_yes_after_it() {
    let kind = DraftOf {
        field: "draft".into(),
        ever: "ever".into(),
        again: "again".into(),
        ends: "make_ready".into(),
    };
    let says = |draft, ever, again| {
        let (draft, ever) = (Value::YesNo(draft), Value::YesNo(ever));
        of([("draft", draft), ("ever", ever), ("again", number(again))])
    };
    let never = says(false, false, 0.0);
    let was = says(false, true, 0.0);
    let twice = says(false, true, 2.0);
    let nothing = DraftKept::default();
    let known = DraftKept {
        was: true,
        ..nothing
    };
    let yes = DraftKept { yes: true, ..known };
    let more = DraftKept { again: 3, ..yes };
    let cases = [
        (&never, nothing, Drafted::No, "a usual one goes on"),
        (&was, nothing, Drafted::Unapproved, "Orchard did not know"),
        (&never, known, Drafted::Unapproved, "only Orchard knows"),
        (&was, yes, Drafted::No, "the owner said yes"),
        (&twice, yes, Drafted::No, "also after several times"),
        (&twice, more, Drafted::Unknown, "it cannot get less"),
        (&says(true, true, 0.0), yes, Drafted::Still, "a draft"),
        (&says(true, false, 0.0), nothing, Drafted::Still, "a draft"),
        (
            &of([("draft", Value::YesNo(true))]),
            yes,
            Drafted::Still,
            "a draft",
        ),
        (
            &says(false, false, 1.0),
            yes,
            Drafted::Unknown,
            "that cannot be",
        ),
        (&of([]), yes, Drafted::Unknown, "nobody knows anything"),
    ];
    for (now, kept, drafted, why) in cases {
        assert_eq!(Drafted::of(Some(&kind), now, kept), drafted, "{why}");
    }
    // Each of the three has to be there, and nothing else counts for it.
    for name in ["draft", "ever", "again"] {
        for instead in [
            None,
            Some(word("no")),
            Some(number(-1.0)),
            Some(number(0.5)),
        ] {
            let mut now = was.clone();
            now.remove(name);
            now.extend(instead.clone().map(|value| (name.to_owned(), value)));
            let drafted = Drafted::of(Some(&kind), &now, yes);
            assert_eq!(drafted, Drafted::Unknown, "{name} is {instead:?}");
        }
    }
    // This artifact type cannot tell. Then only what is no pull request can act.
    assert_eq!(Drafted::of(None, &of([]), nothing), Drafted::No);
    assert_eq!(Drafted::of(None, &of([]), known), Drafted::Unapproved);
    assert_eq!(Drafted::of(None, &of([]), yes), Drafted::No);
    for kept in [nothing, known, yes] {
        let there = DraftKept {
            pull_request: true,
            ..kept
        };
        assert_eq!(Drafted::of(None, &never, there), Drafted::Untold);
        let told = Drafted::of(Some(&kind), &never, there);
        assert_eq!(told, Drafted::of(Some(&kind), &never, kept));
    }

    let now = of([("test", word("passed")), ("percent", number(20.0))]);
    for (who, asker) in [
        (Who::ByItself, Asker::Orchard),
        (Who::Lead, Asker::Lead),
        (Who::Worker, Asker::Worker),
    ] {
        let wants = of([("percent", number(30.0))]);
        let says = |standing| steps(who, None).allows(asker, &wants, &now, standing, None);
        for drafted in [
            Drafted::Unknown,
            Drafted::Untold,
            Drafted::Still,
            Drafted::Unapproved,
        ] {
            let standing = Standing { drafted, ..GOOD };
            assert_eq!(says(standing), Err(No::Draft(drafted)));
        }
        // Nor what ends a draft, wherever that is.
        let ends_draft = true;
        let standing = Standing { ends_draft, ..GOOD };
        assert_eq!(says(standing), Err(No::OnlyOwner));
    }
}

#[test]
fn the_address_of_a_pull_request_is_known_in_every_form() {
    for link in [
        "https://github.com/tide/timer/pull/7",
        "https://github.com/tide/timer/pull/7/",
        "https://github.com/tide/timer/pull/7/files#diff-1",
        "https://github.com/tide/timer/pull/7?plain=1",
        "https://github.com//tide/timer/PULL/7",
        "https://git.cafe.example/tide/timer/pull/7",
        "https://api.github.com/repos/tide/timer/pulls/7",
        "https://git.cafe.example/api/v3/repos/tide/timer/pulls/7",
    ] {
        assert!(is_pull_request(link), "{link}");
    }
    for link in [
        "https://github.com/tide/timer/pulls",
        "https://github.com/tide/timer/issues/7",
        "https://github.com/tide/timer/pull/new",
        "https://github.com/pull/7",
        "https://github.com/tide/pull/7",
        "github.com/tide/timer/pull/7",
        "",
    ] {
        assert!(!is_pull_request(link), "{link}");
    }
}

/// What it means to leave one out is up to the artifact type, so it can be more than the owner allowed.
#[test]
fn an_input_with_a_limit_has_to_be_there() {
    let optional = Input {
        optional: true,
        ..percent()
    };
    assert_eq!(check_input(&[optional], &Values::new()), Ok(()));
    let within = Limit::Within {
        at_least: None,
        at_most: Some(5.0),
    };
    for (limit, may) in [
        (Limit::Is(number(5.0)), false),
        (within, false),
        (Limit::Open, true),
    ] {
        let rule = Choice {
            conditions: vec![],
            input: [("percent".into(), limit)].into(),
            ..steps(Who::Worker, None)
        };
        let nothing = Values::new();
        let said = rule.allows(Asker::Worker, &nothing, &nothing, GOOD, None);
        let no = Err(No::Input("percent".into()));
        assert_eq!(said, if may { Ok(nothing) } else { no });
    }
}

#[test]
fn steps_wait_for_their_hours_and_then_go_on_from_what_they_made() {
    let now = of([("test", word("passed")), ("percent", number(20.0))]);
    let rule = steps(Who::ByItself, Some(24));
    let made = |ago| Standing {
        same_grounds: true,
        last_ago: Some(ago),
        ..GOOD
    };
    let asks = |standing| rule.allows(Asker::Orchard, &Values::new(), &now, standing, None);
    assert_eq!(asks(made(24 * HOUR - 1)), Err(No::TooSoon));
    assert!(asks(made(24 * HOUR)).is_ok());
    let same = Standing {
        acted_on_version: true,
        last_ago: Some(48 * HOUR),
        ..GOOD
    };
    assert_eq!(asks(same), Err(No::Already));
}

#[test]
fn only_whom_the_owner_chose_may_and_only_within_the_limits() {
    let now = of([("test", word("passed")), ("percent", number(20.0))]);
    let wants = |n| of([("percent", number(n))]);
    for who in [Who::Owner, Who::Lead, Who::Worker, Who::ByItself] {
        for asker in [Asker::Lead, Asker::Worker, Asker::Orchard] {
            let said = steps(who, None).allows(asker, &wants(25.0), &now, GOOD, None);
            let fits = matches!(
                (who, asker),
                (Who::Lead, Asker::Lead)
                    | (Who::Worker, Asker::Worker)
                    | (Who::ByItself, Asker::Orchard)
            );
            assert_eq!(said.is_ok(), fits, "{who:?} {asker:?}");
            assert!(fits || said == Err(No::NotTheirs));
        }
    }
    let worker = steps(Who::Worker, None);
    let asks = |n| worker.allows(Asker::Worker, &wants(n), &now, GOOD, None);
    assert!(asks(30.0).is_ok());
    for n in [20.0, 19.0, 31.0, 100.0] {
        assert_eq!(asks(n), Err(No::Input("percent".into())), "{n}");
    }
    let other = of([("percent", number(25.0)), ("force", Value::YesNo(true))]);
    let said = worker.allows(Asker::Worker, &other, &now, GOOD, None);
    assert_eq!(said, Err(No::Input("force".into())));
    let open = Choice {
        input: [("text".to_owned(), Limit::Open)].into(),
        ..steps(Who::Worker, None)
    };
    let comment = of([("text", word("Done."))]);
    // A comment makes no new version, so a second one for the same version is allowed.
    let again = Standing {
        acted_on_version: true,
        ..GOOD
    };
    assert_eq!(
        open.allows(Asker::Worker, &comment, &now, again, None),
        Ok(comment)
    );
}

/// Two switches in one file share a version. Somebody who edits the other one must not set off a rule.
#[test]
fn a_new_version_alone_is_no_new_reason() {
    let field = |name: &str, per_version| Field {
        name: name.into(),
        of: Type::Choice,
        per_version,
    };
    let fields = [
        field("state", false),
        field("test", true),
        field("percent", false),
    ];
    let rule = Choice {
        conditions: ["state", "test"]
            .map(|name| Condition {
                of: Of::Field(name.into()),
                test: Test::Is(word("good")),
            })
            .to_vec(),
        ..steps(Who::ByItself, None)
    };
    let grounds = |rule: &Choice, version: &str, values: Values| {
        let now = Reading {
            version: version.into(),
            fields: values,
            ..Reading::default()
        };
        rule.grounds(&fields, &now)
    };
    let of_state = Choice {
        conditions: rule.conditions[..1].to_vec(),
        ..rule.clone()
    };
    let good = |percent| {
        of([
            ("state", word("good")),
            ("percent", number(percent)),
            ("owner", word("Kim")),
        ])
    };

    let before = grounds(&of_state, "v1", good(10.0));
    assert!(!grounds(&of_state, "v2", good(10.0)).differ_from(&before));
    assert!(grounds(&of_state, "v1", good(20.0)).differ_from(&before));
    let unknown = of([("percent", number(10.0))]);
    assert!(!grounds(&of_state, "v2", unknown).differ_from(&before));

    // Its own step is what counts from then on, so only somebody else's change is a new reason.
    let after = before.after_own(&grounds(&of_state, "v2", good(20.0)), Some("v2"));
    assert!(!grounds(&of_state, "v3", good(20.0)).differ_from(&after));
    assert!(grounds(&of_state, "v3", good(10.0)).differ_from(&after));

    // A test is about its version, so the next version has a test of its own.
    let tested = |version| {
        let mut values = good(10.0);
        values.insert("test".into(), word("good"));
        grounds(&rule, version, values)
    };
    assert!(tested("v2").differ_from(&tested("v1")));
    assert!(tested("v2").differ_from(&tested("v1").after_own(&tested("v2"), None)));
    assert!(!tested("v2").differ_from(&tested("v1").after_own(&tested("v2"), Some("v2"))));
}

#[test]
fn a_text_keeps_to_its_line_and_its_length() {
    let input = |of| Input { of, ..percent() };
    for (of, text, fits) in [
        (Type::Text, "One line".to_owned(), true),
        (Type::Text, "Two\nlines".into(), false),
        (Type::Text, "é".repeat(2_001), false),
        (Type::LongText, "Two\nlines".into(), true),
        (Type::LongText, "é".repeat(16_000), true),
        (Type::LongText, "é".repeat(16_001), false),
    ] {
        assert_eq!(input(of).takes(&word(&text)), fits, "{of:?} {}", text.len());
    }
}

fn percent() -> Input {
    Input {
        name: "percent".into(),
        title: "Percent".into(),
        of: Type::Number,
        values: vec![],
        value_titles: ValueTitles::new(),
        at_least: Some(0.0),
        at_most: Some(100.0),
        optional: false,
        starts_with: Some("percent".into()),
        values_from: None,
        entries: vec![],
    }
}

#[test]
fn an_input_names_an_entry_of_its_sort_that_is_there() {
    let input = Input {
        name: "about".into(),
        title: "Remark".into(),
        of: Type::Text,
        optional: true,
        entries: vec!["remark".into(), "question".into()],
        ..percent()
    };
    let inputs = [percent(), input];
    let sort_of = |id: &str| match id {
        "r1" => Some("remark"),
        "q1" => Some("question"),
        "a1" => Some("answer"),
        _ => None,
    };
    let check = |given: Values| check_entries(&inputs, &given, sort_of);
    for fits in ["r1", "q1"] {
        assert_eq!(check(of([("about", word(fits))])), Ok(()), "{fits}");
    }
    for wrong in [word("a1"), word("r"), word(""), number(1.0)] {
        let why = check(of([("about", wrong)])).unwrap_err();
        assert_eq!(
            why,
            "Remark names nothing that Orchard has read, or something that is gone."
        );
    }
    // Whether one may be missing is for `check_input`. Any other text names nothing.
    assert_eq!(check(of([("percent", word("r9"))])), Ok(()));
}

fn titled() -> Vec<Titled> {
    let one = |name: &str, title: &str, of, values: &[&str]| Titled {
        field: Field {
            name: name.into(),
            of,
            per_version: false,
        },
        title: title.into(),
        values: values.iter().map(|value| (*value).into()).collect(),
        value_titles: ValueTitles::new(),
    };
    vec![
        one("test", "Test", Type::Choice, &["passed", "failed"]),
        one("percent", "People who get it", Type::Number, &[]),
        one("label", "Label", Type::Text, &[]),
        one("since", "Since", Type::Time, &[]),
    ]
}

#[test]
fn a_choice_that_makes_no_sense_is_not_saved() {
    let check = |choice: &Choice| check_choice(choice, &[percent()], &titled());
    let good = steps(Who::ByItself, Some(24));
    assert_eq!(check(&good), Ok(()));
    let with = |change: &dyn Fn(&mut Choice)| {
        let mut choice = good.clone();
        change(&mut choice);
        choice
    };
    let test = |field: &str, test: Test| Condition {
        of: Of::Field(field.into()),
        test,
    };
    let input = |limit| [("percent".to_owned(), limit)].into();
    let bad = [
        with(&|c| c.conditions.clear()),
        with(&|c| c.every_hours = Some(0)),
        with(&|c| c.conditions = vec![test("label", Test::Is(word("ok")))]),
        with(&|c| c.conditions = vec![test("since", Test::Is(word("2026-12-25T08:00:00Z")))]),
        with(&|c| c.conditions = vec![test("test", Test::Is(word("great")))]),
        with(&|c| c.conditions = vec![test("test", Test::AtLeast(1.0))]),
        with(&|c| c.conditions = vec![test("other", Test::AtLeast(1.0))]),
        with(&|c| c.input = input(Limit::Open)),
        with(&|c| {
            c.input = input(Limit::Within {
                at_least: None,
                at_most: Some(5.0),
            })
        }),
        with(&|c| c.input = input(Limit::Is(number(101.0)))),
        with(&|c| c.input = input(Limit::Is(word("25")))),
        with(&|c| c.input.clear()),
        with(&|c| c.conditions = vec![part_is("acme/e2e", "great")]),
        with(&|c| {
            c.again = Some(Again {
                tries: 0,
                minutes: 5,
            })
        }),
        with(&|c| {
            c.again = Some(Again {
                tries: 3,
                minutes: 0,
            })
        }),
        with(&|c| {
            c.who = Who::Worker;
            c.again = Some(Again::default());
        }),
        with(&|c| {
            c.input
                .insert("force".into(), Limit::Is(Value::YesNo(true)));
        }),
    ];
    for choice in &bad {
        assert!(check(choice).is_err(), "{choice:?}");
    }
    let agent = with(&|c| {
        c.who = Who::Worker;
        c.conditions.clear();
        c.input = input(Limit::Open);
    });
    assert_eq!(check(&agent), Ok(()));
    let merge = with(&|c| {
        c.conditions.push(part_is("acme/e2e", "passed"));
        c.again = Some(Again::default());
    });
    assert_eq!(check(&merge), Ok(()));
}

fn part_is(name: &str, state: &str) -> Condition {
    Condition {
        of: Of::Part(name.into()),
        test: Test::Is(word(state)),
    }
}

/// "Run CI" while there is no run of it, which only the first ask can find.
#[test]
fn only_a_failed_request_is_asked_for_once_more_and_only_within_its_limit() {
    let rule = Choice {
        conditions: vec![
            part_is("acme/e2e", "missing"),
            part_is("acme/lint", "passed"),
        ],
        input: BTreeMap::new(),
        ..steps(Who::ByItself, None)
    };
    let failed = Last {
        failed: true,
        same_version: true,
        tries: 1,
        next_in: Some(0),
    };
    let again = |last| Standing {
        acted_on_version: true,
        same_grounds: true,
        last: Some(last),
        ..GOOD
    };
    let now = of([
        ("part acme/e2e", word("failed")),
        ("part acme/lint", word("passed")),
    ]);
    let asks = |now: &Values, standing| {
        let part = Some("acme/e2e");
        rule.allows(Asker::Orchard, &Values::new(), now, standing, part)
    };
    assert_eq!(asks(&now, again(failed)), Ok(Values::new()));
    assert_eq!(asks(&now, GOOD), Err(No::Condition(0)));
    let with = |change: &dyn Fn(&mut Last)| {
        let mut last = failed;
        change(&mut last);
        again(last)
    };
    let happened = with(&|last| last.failed = false);
    assert_eq!(asks(&now, happened), Err(No::Already));
    let too_soon = with(&|last| last.next_in = Some(1));
    assert_eq!(asks(&now, too_soon), Err(No::Pause));
    let ended = with(&|last| last.next_in = None);
    assert_eq!(asks(&now, ended), Err(No::NoMoreTries));
    let at_work = Standing {
        at_work: true,
        ..again(failed)
    };
    assert_eq!(asks(&now, at_work), Err(No::AtWork));
    let lint = of([("part acme/lint", word("running"))]);
    assert_eq!(asks(&lint, again(failed)), Err(No::Condition(1)));

    // A test that failed ends it, wherever it stands and whatever else only holds the try up.
    let mut orders = rule.clone();
    orders.conditions = vec![
        part_is("acme/e2e", "missing"),
        part_is("acme/lint", "passed"),
        part_is("acme/docs", "passed"),
        part_is("acme/unit", "passed"),
    ];
    let mixed = of([
        ("part acme/e2e", word("failed")),
        ("part acme/lint", word("running")),
        ("part acme/unit", word("failed")),
    ]);
    let paused = Standing {
        paused: true,
        ..again(failed)
    };
    for turn in 0..4 {
        let all = &orders.conditions;
        let real = all
            .iter()
            .position(|one| *one == part_is("acme/unit", "passed"));
        for standing in [again(failed), at_work, paused] {
            let no = orders.allows(
                Asker::Orchard,
                &Values::new(),
                &mixed,
                standing,
                Some("acme/e2e"),
            );
            let no = no.unwrap_err();
            assert_eq!(no, No::Condition(real.unwrap()), "{turn}");
            let why = in_the_way(&orders, Some(&no), None, &mixed);
            assert_eq!(why, Some(Unmet::Real));
        }
        // The pause is over first, because what a failure stirs up can settle in it.
        let no = orders.allows(Asker::Orchard, &Values::new(), &mixed, too_soon, None);
        assert_eq!(no, Err(No::Pause));
        orders.conditions.rotate_left(1);
    }
    let not_possible = part_is("acme/unit", "passed");
    let why = in_the_way(&orders, Some(&No::AtWork), Some(&not_possible), &mixed);
    assert_eq!(why, Some(Unmet::Real));

    // After a failure other content is a new reason, although nothing that the rule names is new.
    let fresh = of([
        ("part acme/e2e", word("missing")),
        ("part acme/lint", word("passed")),
    ]);
    let other = |failed| Standing {
        acted_on_version: false,
        ..with(&|last| {
            last.same_version = false;
            last.failed = failed;
            last.next_in = None;
        })
    };
    assert_eq!(asks(&fresh, other(true)), Ok(Values::new()));
    assert_eq!(asks(&fresh, other(false)), Err(No::Already));

    // An agent has the same limit, and only then the owner answers.
    let worker = Choice {
        conditions: vec![],
        input: BTreeMap::new(),
        ..steps(Who::Worker, None)
    };
    let wants = |tries| {
        let last = with(&|last| {
            last.tries = tries;
            last.next_in = None;
        });
        let nothing = Values::new();
        worker.allows(Asker::Worker, &nothing, &now, last, Some("acme/e2e"))
    };
    assert!(wants(2).is_ok());
    assert_eq!(wants(3), Err(No::NoMoreTries));
}

#[test]
fn a_part_that_was_asked_about_is_missing_only_if_the_program_answered() {
    let part = |version: &str, run: &str, state| Part {
        name: "e2e".into(),
        version: version.into(),
        run: run.into(),
        state,
        outcome: None,
        link: None,
    };
    let look = |parts| Look {
        place: None,
        title: String::new(),
        link: None,
        acts_as: None,
        reading: Reading {
            version: "v2".into(),
            ..Reading::default()
        },
        signed: vec![],
        data: String::new(),
        contains: None,
        measured: None,
        logs: None,
        details: None,
        why_failed: None,
        parts,
    };
    let of_version = |version: &str, runs: Option<Vec<Part>>| {
        let asked = vec![("e2e".to_owned(), version.to_owned())];
        let look: Look = look(runs.map(|runs| Followed { asked, runs })).with_parts();
        look.reading.fields.get("part e2e").cloned()
    };
    let state = |runs| of_version("v2", runs);
    assert_eq!(of_version("v1", Some(vec![])), None);
    assert_eq!(state(None), None);
    assert_eq!(state(Some(vec![])), Some(word("missing")));
    let old = part("v1", "1", PartState::Passed);
    assert_eq!(state(Some(vec![old.clone()])), Some(word("missing")));
    let all = vec![
        old,
        part("v2", "3", PartState::Running),
        part("v2", "2", PartState::Failed),
    ];
    assert_eq!(state(Some(all)), Some(word("running")));
}

#[test]
fn a_choice_and_an_action_read_as_sentences() {
    let mut fields = titled();
    fields[0].value_titles = [("passed".to_owned(), "All passed".to_owned())].into();
    let says = |choice: &Choice, reach| says(choice, reach, "Set the share", &[percent()], &fields);
    let test = |field: &str, test| Condition {
        of: Of::Field(field.into()),
        test,
    };
    let by_itself = steps(Who::ByItself, Some(24));
    assert_eq!(
        says(&by_itself, Reach::Task),
        "Orchard does “Set the share” by itself for this task, with “Percent” 10 above “People who \
         get it”, at most 50, as soon as “Test” is “All passed”. It does it for exactly the version \
         that it checked, and once for each version, at most every 24 hours."
    );
    let with_tries = |tries, minutes| {
        let again = Some(Again { tries, minutes });
        let said = says(
            &Choice {
                again,
                ..by_itself.clone()
            },
            Reach::Task,
        );
        said.split_once(" every 24 hours.").unwrap().1.to_owned()
    };
    assert_eq!(
        with_tries(3, 5),
        " If that fails, it tries again after 5 minutes and then after longer pauses, 3 times in all."
    );
    assert_eq!(
        with_tries(2, 1),
        " If that fails, it tries once more after a minute."
    );
    assert_eq!(with_tries(1, 5), " If that fails, it does not try again.");
    let fixed = Choice {
        conditions: vec![
            test("percent", Test::AtLeast(5.0)),
            test("percent", Test::Is(number(7.0))),
            test("test", Test::Is(word("not_run"))),
        ],
        input: [("percent".to_owned(), Limit::Is(number(25.0)))].into(),
        ..steps(Who::ByItself, Some(1))
    };
    assert_eq!(
        says(&fixed, Reach::Project),
        "Orchard does “Set the share” by itself, with “25” as “Percent”, as soon as “People who get \
         it” is at least 5, “People who get it” is 7 and “Test” is “not run”. It does it for exactly \
         the version that it checked, and once for each version, at most every hour."
    );
    assert_eq!(
        says(&steps(Who::Owner, None), Reach::Artifact),
        "“Set the share” waits for you each time for this one."
    );
    let within = Limit::Within {
        at_least: Some(5.0),
        at_most: Some(50.0),
    };
    let lead = Choice {
        input: [("percent".to_owned(), within)].into(),
        ..steps(Who::Lead, Some(24))
    };
    assert_eq!(
        says(&lead, Reach::Project),
        "The Lead may do “Set the share” without asking you, with “Percent” at least 5 and at most \
         50, if “Test” is “All passed”, at most every 24 hours. Otherwise it is a draft for you."
    );
    let any = Choice {
        conditions: vec![],
        input: [("percent".to_owned(), Limit::Open)].into(),
        ..steps(Who::Worker, None)
    };
    assert_eq!(
        says(&any, Reach::Project),
        "The worker of a linked task may do “Set the share” without asking you, with any “Percent”. \
         Otherwise it is a draft for you."
    );
    let sentence = "{percent} % get {it}, {percent} %.";
    let given = of([("percent", number(25.0))]);
    assert_eq!(
        filled(sentence, &[percent()], &given),
        "25 % get {it}, 25 %."
    );
    let input = Input {
        of: Type::Text,
        ..percent()
    };
    let given = of([("percent", word("{percent}"))]);
    assert_eq!(
        filled("Writes {percent}.", &[input], &given),
        "Writes {percent}."
    );
}

#[test]
fn a_value_reads_as_a_part_of_its_sentence() {
    let titles = [("squash", "As one commit"), ("ff", "FF only")];
    let titles = titles.map(|(value, title)| (value.to_owned(), title.to_owned()));
    let how = Input {
        name: "how".into(),
        of: Type::Choice,
        value_titles: titles.into(),
        ..percent()
    };
    let says = |sentence: &str, value: &str| {
        filled(
            sentence,
            std::slice::from_ref(&how),
            &of([("how", word(value))]),
        )
    };
    assert_eq!(
        says("It goes in {how}.", "squash"),
        "It goes in as one commit."
    );
    assert_eq!(
        says("{how}: it goes in.", "squash"),
        "As one commit: it goes in."
    );
    assert_eq!(says("It goes in {how}.", "ff"), "It goes in FF only.");
    // What somebody wrote stays as it is.
    assert_eq!(says("It goes into {how}.", "Main"), "It goes into Main.");
}

#[test]
fn a_part_is_compared_like_a_field_and_is_about_its_version() {
    let part = Of::Part("acme/e2e".into());
    assert_eq!(part.key(), "part acme/e2e");
    for of in [part.clone(), Of::Field("part".into())] {
        assert_eq!(Of::at(&of.key()), of);
    }
    let condition = Condition {
        of: part,
        test: Test::Is(word("missing")),
    };
    assert_eq!(condition_says(&condition, &[]), "“acme/e2e” is “missing”");
    let reading = |version: &str, state: &str| Reading {
        version: version.into(),
        fields: of([("part acme/e2e", word(state)), ("other", word("on"))]),
        ..Reading::default()
    };
    let now = reading("v1", "missing");
    assert_eq!(condition.holds(&now.fields), Some(true));
    assert_eq!(condition.holds(&of([("acme/e2e", word("missing"))])), None);

    let rule = Choice {
        conditions: vec![condition],
        input: BTreeMap::new(),
        ..steps(Who::ByItself, None)
    };
    let before = rule.grounds(&[], &now);
    assert_eq!(before, Grounds::of_all(&[], &now));
    assert!(!rule.grounds(&[], &now).differ_from(&before));
    assert!(
        rule.grounds(&[], &reading("v2", "missing"))
            .differ_from(&before)
    );
}

#[test]
fn a_change_arrives_and_leaves_only_with_a_clear_answer() {
    let mut known: Vec<Contained> = vec![];
    let mut says = |is: Contains| {
        let mut now = vec![Contained {
            is,
            ..Contained::cannot_tell("c1", "So it is.")
        }];
        let news = Contained::turned(&known, &mut now);
        known = now;
        let about = |one: &News| {
            assert_eq!(one.is, Some(word("c1")));
            one.event.clone()
        };
        news.iter().map(about).collect::<Vec<_>>()
    };
    let nothing: [&str; 0] = [];
    // It is no news that something is not there yet.
    assert_eq!(says(Contains::No), nothing);
    assert_eq!(says(Contains::CannotTell), nothing);
    assert_eq!(says(Contains::Yes), [ARRIVED]);
    assert_eq!(says(Contains::CannotTell), nothing);
    assert_eq!(says(Contains::Yes), nothing);
    assert_eq!(says(Contains::CannotTell), nothing);
    assert_eq!(says(Contains::No), [LEFT]);
    assert_eq!(says(Contains::No), nothing);
    assert_eq!(says(Contains::Yes), [ARRIVED]);

    let yes = known.remove(0).unread();
    assert_eq!(yes.is, Contains::CannotTell);
    assert_eq!(
        yes.says,
        "The last look could not read it. The last answer was yes."
    );
}

#[test]
fn looking_past_a_wait_never_gives_a_rule_a_new_right() {
    let fields = of([("test", word("waiting")), ("percent", number(20.0))]);
    let choice = steps(Who::ByItself, Some(24));
    let waiting = Standing {
        at_work: true,
        interrupted: Some(false),
        paused: true,
        last_ago: Some(0),
        ..GOOD
    };
    assert!(choice.after_wait(waiting, &fields));
    assert_eq!(
        choice.allows(Asker::Orchard, &Values::new(), &fields, waiting, None),
        Err(No::Paused)
    );
    let retry = |next_in| Standing {
        last: Some(Last {
            failed: true,
            same_version: true,
            tries: 1,
            next_in,
        }),
        ..waiting
    };
    assert!(choice.after_wait(retry(Some(100)), &fields));
    for blocked in [
        retry(None),
        Standing {
            interrupted: Some(true),
            ..waiting
        },
        Standing {
            confirmed: false,
            ..waiting
        },
        Standing {
            acted_on_version: true,
            ..waiting
        },
        Standing {
            ends_draft: true,
            ..waiting
        },
        Standing {
            in_a_row: IN_A_ROW,
            ..waiting
        },
        Standing {
            rests: true,
            ..waiting
        },
        Standing {
            unplaced: true,
            ..waiting
        },
        Standing {
            merging: Merging::Held,
            ..waiting
        },
    ] {
        assert!(!choice.after_wait(blocked, &fields), "{blocked:?}");
    }
    assert!(!steps(Who::Owner, None).after_wait(waiting, &fields));
    assert!(!choice.after_wait(waiting, &of([("percent", number(50.0))])));
}

#[test]
fn a_failed_look_or_check_cannot_hide_a_decision() {
    use crate::merging::{InOrchard, MergeOf, Place, Work};
    let field = |name: &str| {
        vec![Condition {
            of: Of::Field(name.into()),
            test: Test::Is(Value::YesNo(true)),
        }]
    };
    let kind = MergeOf {
        hold: "hold".into(),
        unopposed: field("clear"),
        reviewed: field("approved"),
        checked: field("passed"),
        ..MergeOf::default()
    };
    let ok = InOrchard {
        work: Work::Accepted,
        reviewed: true,
        ..InOrchard::default()
    };
    let mut fields = of([
        ("hold", Value::YesNo(false)),
        ("clear", Value::YesNo(true)),
        ("passed", Value::YesNo(false)),
    ]);
    for now in [&Values::new(), &fields] {
        for (here, person) in [
            (ok, None),
            (InOrchard { held: true, ..ok }, Some(Reason::Held)),
            (
                InOrchard {
                    opposed: true,
                    ..ok
                },
                Some(Reason::Opposed),
            ),
            (
                InOrchard {
                    awaited: true,
                    ..ok
                },
                None,
            ),
            (
                InOrchard {
                    place: Place::Out,
                    ..ok
                },
                Some(Reason::Out),
            ),
            (
                InOrchard {
                    taken_back: true,
                    ..ok
                },
                Some(Reason::TakenBack),
            ),
        ] {
            let mut decision = Decision::default();
            decision.at_source(&kind, now, here);
            if here.awaited {
                assert!(decision.reasons.contains(&Reason::ReviewInOrchard));
            }
            assert!(decision.reasons.contains(&Reason::Checks));
            assert_eq!(decision.armed(), person.is_none(), "{decision:?}");
            if let Some(reason) = person {
                assert!(decision.reasons.contains(&reason));
            }
            assert_ne!(Merging::of(Some(&kind), now, here), Merging::Free);
        }
    }
    fields.insert("passed".into(), Value::YesNo(true));
    assert_eq!(Merging::of(Some(&kind), &fields, ok), Merging::Free);
}
