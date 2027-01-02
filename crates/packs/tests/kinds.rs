// Guards rights, leaves: what an artifact type may say and do, and no secret gets out in its words
// Runs with: artifact-types
// In Orchard: yes
//! The example of the contract, and what an artifact type must not say.
#![cfg(unix)]

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use orchard_core::{
    artifact::{Contains, Measured, Measurement, Value as Plain, Values},
    effective::{Place, resolve},
};
use orchard_packs::{
    Act, Acted, Ask, AtMoment, Create, Find, Follow, Kind, Misfit, Moment, Seen, ToLook,
    check_kind_of_artifact, is_kind_link, load_kinds, read_override, value_of,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn contract() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/artifact")
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// A copy of the example that a test can change.
fn example() -> TempDir {
    copy_kind(&contract().join("example"))
}

fn copy_kind(source: &Path) -> TempDir {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let (from, to) = (
                entry.as_ref().unwrap().path(),
                to.join(entry.unwrap().file_name()),
            );
            match from.is_dir() {
                true => copy(&from, &to),
                false => drop(fs::copy(&from, &to).unwrap()),
            }
        }
    }
    let folder = TempDir::new().unwrap();
    copy(source, folder.path());
    folder
}

fn change(folder: &TempDir, file: &str, change: impl FnOnce(&mut Value)) {
    let path = folder.path().join(file);
    let mut value = read(&path);
    change(&mut value);
    fs::write(path, value.to_string()).unwrap();
}

fn check(folder: &TempDir) -> Result<(usize, usize), Vec<Misfit>> {
    let work = TempDir::new().unwrap();
    let path = std::env::var("PATH").unwrap();
    let fits = check_kind_of_artifact(folder.path(), work.path(), &path)?;
    Ok((fits.cases, fits.steps))
}

fn why(folder: &TempDir) -> String {
    let all = check(folder).unwrap_err();
    let all: Vec<_> = all
        .iter()
        .map(|one| format!("{}: {}", one.place, one.why))
        .collect();
    all.join("\n")
}

#[test]
fn outside_addresses_keep_their_spelling() {
    let cases = include_str!("../../../contracts/artifact/addresses.json");
    for (address, offered) in serde_json::from_str::<Vec<(String, bool)>>(cases).unwrap() {
        assert_eq!(is_kind_link(&address), offered, "{address}");
    }
}

#[test]
fn the_example_fits() {
    assert_eq!(check(&example()).unwrap(), (6, 20));
}

/// Its recorded cases go stale unnoticed otherwise, as when a reading gets another field.
fn fits(kind: &str) {
    let path = std::env::var("PATH").unwrap();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types");
    let work = TempDir::new().unwrap();
    let fits = check_kind_of_artifact(&folder.join(kind), work.path(), &path);
    let fits = fits.unwrap_or_else(|all| panic!("{kind}: {all:?}"));
    assert!(fits.cases > 0, "{kind}");
}

#[test]
#[cfg_attr(on_a_mac_too, doc = "It locks and replaces a file")]
fn the_kind_of_a_flag_in_a_file_fits() {
    fits("flag-file");
}

#[test]
#[cfg_attr(on_a_mac_too, doc = "It locks and replaces a file")]
fn a_look_at_another_operation_cannot_stand_for_a_lost_answer() {
    let folder = copy_kind(&contract().join("../../artifact-types/flag-file"));
    change(&folder, "cases/end.json", |case| {
        case["steps"][4]["ask"]["operation"] = json!("another");
    });
    assert!(why(&folder).contains("`did_it` for `end` after it happened"));
}

#[test]
fn the_other_kinds_of_orchard_fit() {
    for kind in ["log-file", "number-file", "pull-request"] {
        fits(kind);
    }
}

#[test]
fn a_kind_that_the_contract_refuses_does_not_load() {
    let refused = read(&contract().join("refused.json"));
    let mut tried = 0;
    for one in refused.as_array().unwrap() {
        if one["file"] == "artifact-type.json" {
            let folder = example();
            change(&folder, "artifact-type.json", |kind| {
                let changes = one["change"].as_object().unwrap().clone();
                kind.as_object_mut().unwrap().extend(changes);
            });
            let loaded = Kind::load(folder.path());
            assert!(loaded.is_err(), "{}", one["why"]);
            tried += 1;
        }
    }
    assert!(tried > 10);
}

/// What deletes it for good stands beside the actions, so nobody who names an action can reach it.
#[test]
fn the_way_to_delete_it_is_no_action_and_no_action_can_take_its_name() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        kind["share"] = json!({"field": "percent", "set": {"action": "set_percent", "input": "percent"},
            "off": {"when": [{"field": "percent", "atMost": 0}], "action": "set_percent",
                "input": {"percent": 0}}});
        kind["ends"] = json!({"title": "Delete it", "says": "Takes it away.",
            "changes": "It is gone.", "protects": "Nothing."});
    });
    let kind = Kind::load(folder.path()).unwrap();
    assert!(kind.ends.is_some());
    assert!(kind.action("end").is_none(), "only the owner's tap has it");
    assert!(kind.actions.iter().all(|one| one.name != "end"));

    change(&folder, "artifact-type.json", |kind| {
        let mut other = kind["actions"][0].clone();
        other["name"] = "end".into();
        kind["actions"].as_array_mut().unwrap().push(other);
    });
    let refused = Kind::load(folder.path()).unwrap_err();
    assert!(
        refused
            .why
            .contains("cannot have an action with the name end")
    );
    // Without a way to delete it that name is one like any other.
    change(&folder, "artifact-type.json", |kind| {
        kind.as_object_mut().unwrap().remove("ends");
    });
    assert!(Kind::load(folder.path()).unwrap().action("end").is_some());
}

#[test]
fn only_a_program_that_checks_the_comparison_can_act_on_it() {
    let folder = example();
    let here = contract().join("../../artifact-types/pull-request/artifact-type.json");
    let file = folder.path().join("artifact-type.json");
    fs::copy(here, &file).unwrap();
    let head = "ab".repeat(20);
    let answer = json!({"comparison":{"number":1,"repository":"a/b","base":"main","head":head,"tip":"cd".repeat(20),"from":"ef".repeat(20),"queue":false}});
    fs::write(
        folder.path().join("main.mjs"),
        format!(r#"console.log('{answer}\n{{"done":true}}')"#),
    )
    .unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let read =
        |kind: &Kind, at: &str| asked(|ask| kind.comparison(ask, "github.com/pr", at, "one"));
    let seen = read(&kind, &head).unwrap();
    assert!(read(&kind, &"ff".repeat(20)).is_err());
    change(&folder, "artifact-type.json", |value| {
        value.as_object_mut().unwrap().remove("comparison");
    });
    let older = Kind::load(folder.path()).unwrap();
    assert!(read(&older, &head).is_err());
    let act = Act {
        artifact: "github.com/pr",
        version: &head,
        action: "merge",
        input: &Values::new(),
        operation: "op-1",
        settings: &Values::new(),
        merges: true,
    };
    let (acted, _, refused) = asked(|ask| {
        older.act_observed(ask, &act, Some("one"), Some(&seen), &mut |_| {
            panic!("never asks")
        })
    });
    assert!(!refused);
    assert!(matches!(acted, Acted::Refused(why) if why.contains("cannot check")));
}

#[test]
fn a_kind_can_say_what_stands_in_the_way_of_a_merge() {
    let folder = example();
    let merge = json!({"hold": "held", "heldBy": "by",
        "unopposed": [{"field": "percent", "atMost": 0}],
        "checked": [{"field": "test", "is": "passed"}],
        "reviewed": [{"field": "approvals", "atLeast": 1}]});
    change(&folder, "artifact-type.json", |kind| {
        let fields = kind["fields"].as_array_mut().unwrap();
        fields.push(json!({"name": "held", "title": "Held", "type": "yes_no"}));
        fields.push(json!({"name": "by", "title": "By", "type": "text"}));
        fields.push(
            json!({"name": "approvals", "title": "Approvals", "type": "number",
            "perVersion": true}),
        );
        kind["actions"][0]["asksBefore"] = json!(true);
        kind["merge"] = merge;
    });
    let read = Kind::load(folder.path()).unwrap().merge.unwrap();
    assert_eq!((&*read.hold, &*read.held_by), ("held", "by"));
    let all = [&read.unopposed, &read.checked, &read.reviewed];
    assert_eq!(all.map(Vec::len), [1; 3]);
    assert_eq!((read.under_way.len(), read.no_checks.len()), (0, 0));
    // Whoever writes a text could then say that it was reviewed.
    let others = json!([{"field": "by", "is": "kim"}]);
    // An approval of an older version is none of this one.
    let older = json!([{"field": "percent", "atLeast": 1}]);
    let wrong = [
        ("hold", json!("by"), "yes_no"),
        ("heldBy", json!("held"), "is no text"),
        ("checked", json!([]), "one in reviewed"),
        ("reviewed", json!([]), "one in reviewed"),
        ("unopposed", json!([]), "one in reviewed"),
        ("reviewed", others, "words of others"),
        ("checked", older.clone(), "without perVersion"),
        ("noChecks", older.clone(), "without perVersion"),
        ("reviewed", older, "without perVersion"),
        (
            "underWay",
            json!([{"field": "none", "is": true}]),
            "not there",
        ),
    ];
    for (name, value, why) in wrong {
        let mut before = Value::Null;
        change(&folder, "artifact-type.json", |kind| {
            before = kind["merge"].clone();
            kind["merge"][name] = value;
        });
        let said = Kind::load(folder.path()).unwrap_err().to_string();
        assert!(said.contains(why), "{name}: {said}");
        change(&folder, "artifact-type.json", |kind| kind["merge"] = before);
    }
    // Somebody can put it on hold in the last moment, and only this lets Orchard say so.
    change(&folder, "artifact-type.json", |kind| {
        kind["actions"][0]["asksBefore"] = json!(false);
    });
    let said = Kind::load(folder.path()).unwrap_err().to_string();
    assert!(said.contains("asksBefore"), "{said}");
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types");
    let merge = |kind| Kind::load(&own.join(kind)).unwrap().merge;
    assert_eq!(merge("pull-request").unwrap().hold, "on_hold");
    assert!(merge("flag-file").is_none());
}
#[test]
fn a_kind_with_drafts_says_what_one_is_what_was_one_and_which_action_ends_it() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        let fields = kind["fields"].as_array_mut().unwrap();
        for (name, of) in [("draft", "yes_no"), ("ever", "yes_no"), ("again", "number")] {
            fields.push(json!({"name": name, "title": name, "type": of}));
        }
        kind["draft"] = json!({"field": "draft", "ever": "ever", "again": "again",
            "ends": "set_percent"});
        kind["actions"][0]["sets"] = json!(["percent", "draft"]);
    });
    let draft = Kind::load(folder.path()).unwrap().draft.unwrap();
    let names = [&draft.field, &draft.ever, &draft.again, &draft.ends];
    assert_eq!(names, ["draft", "ever", "again", "set_percent"]);
    // What was a draft and how often are no less than what is one now.
    for (name, wrong) in [
        ("ever", json!(null)),
        ("ever", json!("again")),
        ("ever", json!("draft")),
        ("again", json!(null)),
        ("again", json!("ever")),
        ("again", json!("gone")),
    ] {
        let good = fs::read_to_string(folder.path().join("artifact-type.json")).unwrap();
        change(&folder, "artifact-type.json", |kind| {
            match wrong.is_null() {
                true => drop(kind["draft"].as_object_mut().unwrap().remove(name)),
                false => kind["draft"][name] = wrong.clone(),
            }
        });
        assert!(Kind::load(folder.path()).is_err(), "{name}: {wrong}");
        fs::write(folder.path().join("artifact-type.json"), good).unwrap();
    }
    // Neither the action that ends a draft nor any other one may be moved by a schedule.
    change(&folder, "artifact-type.json", |kind| {
        kind["share"] = json!({"field": "percent",
            "set": {"action": "set_percent", "input": "percent"},
            "off": {"when": [{"field": "state", "is": "off"}], "action": "set_percent",
                "input": {"percent": 0}}});
    });
    let why = Kind::load(folder.path()).unwrap_err().to_string();
    assert!(why.contains("both draft and share"), "{why}");
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types");
    let draft = |kind| Kind::load(&own.join(kind)).unwrap().draft;
    assert_eq!(draft("pull-request").unwrap().ends, "make_ready");
    assert!(draft("flag-file").is_none());
}

fn values(all: Value) -> Values {
    let all = all.as_object().unwrap().iter();
    all.map(|(name, value)| (name.clone(), value_of(value).unwrap()))
        .collect()
}

fn steps(kind: &str, now: Value) -> Vec<bool> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types");
    let kind = Kind::load(&folder.join(kind)).unwrap();
    kind.steps_at(&values(now))
        .map(|(_, reached)| reached)
        .collect()
}

#[test]
fn each_step_stands_for_itself_until_the_last_one_is_reached() {
    let pull = |now| steps("pull-request", now);
    assert_eq!(pull(json!({})), [false; 4], "nobody knows anything yet");
    let open = json!({"state": "open", "draft": true, "review": "approved"});
    assert_eq!(pull(open), [false, false, true, false]);
    let quiet = json!({"state": "open", "draft": false, "checks": "none", "review": "not_needed"});
    assert_eq!(pull(quiet), [true, true, true, false]);
    let red =
        json!({"state": "open", "draft": false, "checks": "failed", "checks_ended_well": false});
    assert_eq!(pull(red), [true, false, false, false]);
    let merged = json!({"state": "merged", "checks": "failed", "checks_ended_well": false});
    assert_eq!(pull(merged), [true; 4], "nothing is left to do before it");
    let flag = |now| steps("flag-file", now);
    assert_eq!(flag(json!({"state": "off", "percent": 100})), [false; 3]);
}

/// The Host makes an unknown of it, and `check-artifact-type` tells the author.
#[test]
fn a_reading_that_the_contract_refuses_is_unknown_and_fails_its_case() {
    let refused = read(&contract().join("refused.json"));
    let mut tried = 0;
    for one in refused.as_array().unwrap() {
        if one["file"] == "reading" {
            let folder = example();
            let mut reading = json!({"title": "A", "version": "1", "fields": {}});
            let changes = one["change"].as_object().unwrap().clone();
            reading.as_object_mut().unwrap().extend(changes);
            let line = json!({"id": "a", "reading": reading});
            let program = format!(
                "console.log({:?}); console.log('{{\"done\":true}}')",
                line.to_string()
            );
            fs::write(folder.path().join("main.mjs"), program).unwrap();
            let kind = Kind::load(folder.path()).unwrap();
            let seen = asked(|ask| kind.look(ask, &asking(["a"])).unwrap());
            assert!(
                matches!(&seen["a"], Seen::Unknown(why, None) if why.contains("refuses")),
                "{one}: {seen:?}"
            );
            tried += 1;
        }
    }
    assert!(tried > 5);
}

fn asking<const N: usize>(ids: [&str; N]) -> [ToLook; N] {
    ids.map(|id| ToLook {
        id: id.into(),
        ..ToLook::default()
    })
}

fn asked<T>(ask: impl FnOnce(Ask<'_>) -> T) -> T {
    let env = [("PATH".into(), std::env::var("PATH").unwrap())];
    ask(Ask {
        env: &env,
        stop: &AtomicBool::new(false),
        may_start: &|| Ok(()),
        hide: &|text| text.into(),
    })
}

#[test]
fn one_answer_that_does_not_fit_leaves_the_others_alone() {
    let folder = example();
    let lines = [
        json!({"id": "a", "reading": {"title": "A\u{202e}", "version": "1", "fields": {"percent": 5, "owner": "Kim\nand others"}}}),
        json!({"id": "b", "reading": {"title": "B", "version": "1", "fields": {"percent": "5"}}}),
        json!({"id": "d", "unknown": "Too many requests.", "notBefore": "2026-12-25T09:00:00Z"}),
        json!({"done": true}),
    ];
    let program: String = lines
        .iter()
        .map(|line| format!("console.log({:?});\n", line.to_string()))
        .collect();
    fs::write(
        folder.path().join("main.mjs"),
        program.replace("\\u{202e}", "\u{202e}"),
    )
    .unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let seen = asked(|ask| kind.look(ask, &asking(["a", "b", "c", "d"])).unwrap());
    let Seen::Reading(a) = &seen["a"] else {
        panic!("{seen:?}");
    };
    assert_eq!(a.title, "A");
    assert_eq!(
        a.reading.fields["owner"],
        Plain::Text("Kim and others".into())
    );
    assert_eq!(a.reading.fields["percent"], Plain::Number(5.0));
    assert!(
        matches!(&seen["b"], Seen::Unknown(why, None) if why.contains("percent must be a number"))
    );
    assert!(matches!(&seen["c"], Seen::Unknown(why, None) if why.contains("said nothing")));
    assert!(matches!(&seen["d"], Seen::Unknown(_, Some(at)) if at == "2026-12-25T09:00:00Z"));
}

#[test]
fn even_a_discarded_batch_reports_every_reading_of_a_requested_entry() {
    let folder = example();
    for unexpected in [false, true] {
        let mut program = String::new();
        let ids = if unexpected {
            vec!["a", "other", "a"]
        } else {
            vec!["a", "a"]
        };
        for (i, id) in ids.into_iter().enumerate() {
            let reading = json!({"id":id,"reading":{"title":"A","version":i.to_string(),"fields":{"percent":5}}});
            program += &format!("console.log(JSON.stringify({reading}));\n");
        }
        program += "console.log(JSON.stringify({done:true}));";
        fs::write(folder.path().join("main.mjs"), program).unwrap();
        let kind = Kind::load(folder.path()).unwrap();
        let mut versions = vec![];
        let seen = asked(|ask| {
            kind.look_and_note(ask, &asking(["a"]), |id, look| {
                assert_eq!(id, "a");
                versions.push(look.reading.version.clone());
            })
        });
        if unexpected {
            assert!(seen.is_err());
            assert_eq!(versions, ["0", "2"]);
        } else {
            assert!(matches!(seen.unwrap()["a"], Seen::Unknown(..)));
            assert_eq!(versions, ["0", "1"]);
        }
    }
}

#[test]
fn a_broken_batch_still_reports_complete_readings_before_the_failure() {
    let folder = example();
    for last in ["", "console.log('broken')", "process.exitCode = 1"] {
        let reading =
            json!({"id":"a","reading":{"title":"A","version":"now","fields":{"percent":5}}});
        let program = format!("console.log(JSON.stringify({reading}));\n{last}");
        fs::write(folder.path().join("main.mjs"), program).unwrap();
        let kind = Kind::load(folder.path()).unwrap();
        let mut complete = vec![];
        let result = asked(|ask| {
            kind.look_and_note(ask, &asking(["a", "b"]), |id, look| {
                complete.push((id.to_owned(), look.reading.version.clone()));
            })
        });
        assert!(result.is_err());
        assert_eq!(complete, [("a".to_owned(), "now".to_owned())]);
    }
}

/// A program that dies may have done it before.
#[test]
fn only_a_program_that_never_started_did_surely_nothing() {
    let folder = example();
    let input = Values::from([("percent".into(), Plain::Number(25.0))]);
    let act = Act {
        artifact: "a",
        version: "1",
        action: "set_percent",
        input: &input,
        operation: "op-1",
        settings: &Values::new(),
        merges: false,
    };
    fs::write(folder.path().join("main.mjs"), "process.exit(3)").unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let (acted, _) = asked(|ask| kind.act(ask, &act));
    assert!(matches!(acted, Acted::Unsure(_)), "{acted:?}");
    let nowhere = [("PATH".into(), "/nowhere".into())];
    let ask = Ask {
        env: &nowhere,
        stop: &AtomicBool::new(false),
        may_start: &|| Ok(()),
        hide: &|text| text.into(),
    };
    assert!(matches!(kind.act(ask, &act).0, Acted::Refused(_)));
    fs::write(
        folder.path().join("main.mjs"),
        "require('fs').writeFileSync('ran', '')",
    )
    .unwrap();
    let (acted, _) = asked(|ask| {
        let not_now = Ask {
            may_start: &|| Err("its files have changed".into()),
            ..ask
        };
        kind.act(not_now, &act)
    });
    assert!(matches!(acted, Acted::Refused(why) if why.contains("have changed")));
    assert!(!folder.path().join("ran").exists());
    // Whether it happened is still open, although this question never ran.
    assert!(matches!(kind.did_it(ask, &act).0, Acted::Unsure(_)));
}

/// The artifact type is told where the commit is, and nothing of the task or the owner's folder.
#[test]
fn what_opens_a_pull_request_is_told_only_where_the_commit_is() {
    let folder = example();
    let input = json!([
        {"name": "title", "title": "Title", "type": "text"},
        {"name": "text", "title": "Text", "type": "long_text"},
        {"name": "draft", "title": "As a draft", "type": "yes_no"},
    ]);
    change(&folder, "artifact-type.json", |kind| {
        kind["creates"] = json!({"from": "commit", "title": "Open", "says": "Opens it.",
            "input": input, "changes": "It is open.", "seenByOthers": true, "canBeUndone": false});
    });
    let answers = |answer: Value| {
        let program = format!(
            "const fs = process.getBuiltinModule('fs'); fs.writeFileSync('asked', fs.readFileSync(0)); \
             console.log({:?}); console.log('{{\"done\":true}}')",
            answer.to_string()
        );
        fs::write(folder.path().join("main.mjs"), program).unwrap();
        let kind = Kind::load(folder.path()).unwrap();
        assert!(
            kind.action("create").is_none(),
            "nobody can do it at an artifact"
        );
        let input = Values::from([
            ("title".into(), Plain::Text("New menu".into())),
            ("text".into(), Plain::Text("With soup.".into())),
            ("draft".into(), Plain::YesNo(true)),
        ]);
        let new = Create {
            settings: &Values::new(),
            place: "github.com/cafe/shop",
            commit: "9c1d",
            branch: "orchard/new-menu",
            base: "main",
            input: &input,
            operation: "op-1",
        };
        asked(|ask| kind.create(ask, &new)).0
    };
    let made = |place: &str| json!({"did": {"says": "It is open.", "made": {"id": "a", "title": "New menu", "place": place}}});
    assert!(
        matches!(answers(made("github.com/cafe/shop")), Acted::Did { made: Some(one), .. } if one.id == "a")
    );
    assert_eq!(
        read(&folder.path().join("asked")),
        json!({"format": 1, "question": "create", "place": "github.com/cafe/shop",
            "commit": {"id": "9c1d", "branch": "orchard/new-menu", "base": "main"},
            "input": {"title": "New menu", "text": "With soup.", "draft": true},
            "operation": "op-1"})
    );
    let no_name = json!({"did": {"says": "It is open."}});
    let mut only_asked = made("github.com/cafe/shop");
    only_asked["did"]["asked"] = json!(true);
    for unusable in [made("github.com/strange/shop"), no_name, only_asked] {
        assert!(matches!(answers(unusable), Acted::Unsure(_)));
    }
    assert!(matches!(
        answers(json!({"refused": "No."})),
        Acted::Refused(_)
    ));

    let example = example();
    fs::copy(
        folder.path().join("artifact-type.json"),
        example.path().join("artifact-type.json"),
    )
    .unwrap();
    let why = why(&example);
    assert!(
        why.contains("`create` did it") && why.contains("`create` is refused"),
        "{why}"
    );
}

/// It answers each question with the lines in `says.json`, and keeps the question.
const RECORDS: &str = r#"
const { readFileSync, writeFileSync } = require("node:fs");
writeFileSync("question.json", readFileSync(0, "utf8"));
for (const line of JSON.parse(readFileSync("says.json", "utf8"))) console.log(JSON.stringify(line));
console.log('{"done":true}');
"#;

#[test]
fn a_kind_is_asked_about_a_part_only_if_it_knows_parts() {
    let folder = example();
    fs::remove_file(folder.path().join("main.mjs")).unwrap();
    fs::write(folder.path().join("main.cjs"), RECORDS).unwrap();
    change(&folder, "artifact-type.json", |kind| {
        kind["command"] = json!(["node", "./main.cjs"]);
        kind["parts"] = json!({"title": "Job", "outcomes": {"timed_out": "ran out of time"}});
    });
    let kind = Kind::load(folder.path()).unwrap();
    let look = |follow: Vec<Follow>, reading: Value| {
        let mut whole = json!({"title": "A", "version": "2", "fields": {}});
        let more = reading.as_object().unwrap().clone();
        whole.as_object_mut().unwrap().extend(more);
        let lines = json!([{"id": "a", "reading": whole}]);
        fs::write(folder.path().join("says.json"), lines.to_string()).unwrap();
        let asks = ToLook {
            id: "a".into(),
            settings: Values::new(),
            follow,
            contains: vec![],
            measure: None,
            logs: None,
            exact_account: false,
            diff: None,
            why_failed: false,
        };
        let mut seen = asked(|ask| kind.look(ask, &[asks]).unwrap());
        (
            read(&folder.path().join("question.json")),
            seen.remove("a").unwrap(),
        )
    };
    let follow = |own| Follow {
        name: "acme/merge".into(),
        version: "1".into(),
        own,
    };
    let part =
        |run: &str| json!({"name": "acme/merge", "version": "1", "run": run, "state": "running"});

    let (question, seen) = look(vec![], json!({}));
    let same = json!({"format": 1, "question": "look", "artifacts": [{"id": "a"}]});
    assert_eq!(question, same);
    assert!(matches!(seen, Seen::Reading(look) if look.parts.is_none()));

    for (link, expected) in [
        ("https://a.test/run", Some("https://a.test/run")),
        ("https://a.test/a b", None),
    ] {
        let mut run = part("8");
        run["link"] = link.into();
        let entry = json!({"id":"c", "type":"remark", "text":"Checked", "link":link});
        let (_, seen) = look(
            vec![follow(true)],
            json!({"parts":[run], "entries":[entry]}),
        );
        let Seen::Reading(there) = seen else {
            panic!("{seen:?}")
        };
        assert_eq!(there.reading.entries[0].text, "Checked");
        assert_eq!(there.signed[0].link.as_deref(), expected);
        assert_eq!(there.parts.unwrap().runs[0].link.as_deref(), expected);
    }

    let mut failed = part("7");
    failed["state"] = "failed".into();
    failed["outcome"] = "timed_out".into();
    let (question, seen) = look(vec![follow(true)], json!({"parts": [part("8"), failed]}));
    let named = json!([{"name": "acme/merge", "version": "1", "own": true}]);
    assert_eq!(question["artifacts"][0]["follow"], named);
    let Seen::Reading(there) = seen else {
        panic!("{seen:?}");
    };
    let runs = there.parts.unwrap().runs;
    let runs: Vec<_> = runs
        .iter()
        .map(|one| (&*one.run, one.state.name()))
        .collect();
    assert_eq!(runs, [("8", "running"), ("7", "failed")]);
    let (question, _) = look(vec![follow(false)], json!({"parts": []}));
    let named = json!([{"name": "acme/merge", "version": "1"}]);
    assert_eq!(question["artifacts"][0]["follow"], named);

    let changed = |name: &str, value: &str| {
        let mut part = part("8");
        part[name] = value.into();
        part
    };
    for bad in [
        json!([part("8"), part("8")]),
        json!([changed("name", "acme/other")]),
        json!([changed("version", "2")]),
        json!([changed("state", "missing")]),
        json!([changed("outcome", "exploded")]),
        (0..21).map(|run| part(&run.to_string())).collect(),
    ] {
        let (_, seen) = look(vec![follow(false)], json!({"parts": bad}));
        assert!(matches!(seen, Seen::Unknown(..)), "{bad}: {seen:?}");
    }
}

/// What the program leaves out is no yes, and an answer that nobody asked for is no answer.
#[test]
fn a_kind_is_asked_about_a_change_only_if_it_can_tell() {
    let folder = example();
    fs::remove_file(folder.path().join("main.mjs")).unwrap();
    fs::write(folder.path().join("main.cjs"), RECORDS).unwrap();
    change(&folder, "artifact-type.json", |kind| {
        kind["command"] = json!(["node", "./main.cjs"]);
        kind["contains"] = json!(true);
    });
    let look = |changes: &[&str], contains: Option<Value>| {
        let mut reading = json!({"title": "A", "version": "2", "fields": {}});
        if let Some(contains) = contains {
            reading["contains"] = contains;
        }
        let lines = json!([{"id": "a", "reading": reading}]);
        fs::write(folder.path().join("says.json"), lines.to_string()).unwrap();
        let asks = ToLook {
            id: "a".into(),
            contains: changes.iter().map(|&one| one.into()).collect(),
            ..ToLook::default()
        };
        let kind = Kind::load(folder.path()).unwrap();
        let mut seen = asked(|ask| kind.look(ask, &[asks]).unwrap());
        (
            read(&folder.path().join("question.json")),
            seen.remove("a").unwrap(),
        )
    };
    let (question, seen) = look(&[], None);
    assert_eq!(question["artifacts"], json!([{"id": "a"}]));
    assert!(matches!(seen, Seen::Reading(look) if look.contains == Some(vec![])));

    let one = |version: &str, is: &str| json!({"version": version, "is": is, "says": "So\nit is."});
    let said = json!([one("c3", "no"), one("c1", "yes")]);
    let (question, seen) = look(&["c1", "c2", "c3"], Some(said));
    let named = json!(["c1", "c2", "c3"]);
    assert_eq!(question["artifacts"][0]["contains"], named);
    let Seen::Reading(there) = seen else {
        panic!("{seen:?}");
    };
    let there = there.contains.unwrap();
    let all: Vec<_> = there.iter().map(|one| (&*one.version, one.is)).collect();
    assert_eq!(
        all,
        [
            ("c1", Contains::Yes),
            ("c2", Contains::CannotTell),
            ("c3", Contains::No)
        ]
    );
    assert_eq!(there[0].says, "So it is.");

    for (link, expected) in [
        ("https://a.test/change", Some("https://a.test/change")),
        ("https://a.test/a b", None),
    ] {
        let mut row = one("c1", "yes");
        row["link"] = link.into();
        let (_, seen) = look(&["c1"], Some(json!([row])));
        let Seen::Reading(there) = seen else {
            panic!("{seen:?}")
        };
        let change = &there.contains.unwrap()[0];
        assert_eq!(change.says, "So it is.");
        assert_eq!(change.link.as_deref(), expected);
    }

    for bad in [
        json!([one("c2", "yes")]),
        json!([one("c1", "yes"), one("c1", "no")]),
        json!([one("c1", "perhaps")]),
        json!([{"version": "c1", "is": "yes"}]),
        json!({"c1": "yes"}),
    ] {
        let (_, seen) = look(&["c1"], Some(bad.clone()));
        assert!(matches!(seen, Seen::Unknown(..)), "{bad}: {seen:?}");
    }
    change(&folder, "artifact-type.json", |kind| {
        kind["contains"] = json!(false)
    });
    let (_, seen) = look(&[], Some(json!([])));
    assert!(matches!(seen, Seen::Unknown(..)), "{seen:?}");
}

/// Orchard refuses that answer, so its number shows nothing.
#[test]
fn a_number_in_an_older_answer_is_no_case_of_one() {
    let folder = example();
    let program = r#"
        const fs = require("node:fs");
        const { artifacts } = JSON.parse(fs.readFileSync(0, "utf8"));
        const says = (one) => console.log(JSON.stringify(one));
        for (const { id } of artifacts) says({ id, reading: JSON.parse(fs.readFileSync(id, "utf8")) });
        says({ done: true });
    "#;
    fs::write(folder.path().join("main.cjs"), program).unwrap();
    change(&folder, "artifact-type.json", |kind| {
        kind["command"] = json!(["node", "./main.cjs"]);
        kind["measures"] = json!(true);
    });
    let time = |minute: i64| format!("2026-12-25T08:{minute:02}:00Z");
    for (changed, shows) in [(1, false), (3, true)] {
        let step = |reading: Value, measure: Option<Value>| {
            let mut one = json!({"id": "{folder}/a.json"});
            one.as_object_mut()
                .unwrap()
                .extend(measure.map(|measure| ("measure".to_owned(), measure)));
            json!({"files": {"a.json": reading.to_string()},
                "ask": {"question": "look", "artifacts": [one]},
                "answers": [{"id": "{folder}/a.json", "reading": reading}]})
        };
        let first = json!({"title": "A", "version": "1", "changedAt": time(2), "fields": {}});
        let time_of = json!({"from": time(0), "until": time(1)});
        let measured =
            json!({"highest": 1, "lowest": 1, "samples": 1, "from": time(0), "until": time(1)});
        let second = json!({"title": "A", "version": "2", "changedAt": time(changed), "fields": {},
            "measured": measured});
        let mut steps = [step(first, None), step(second, Some(time_of))];
        if shows {
            steps[1]["events"] = json!(["changed"]);
        }
        let case = json!({"why": "An older answer", "steps": steps});
        fs::remove_dir_all(folder.path().join("cases")).unwrap();
        fs::create_dir(folder.path().join("cases")).unwrap();
        fs::write(folder.path().join("cases/older.json"), case.to_string()).unwrap();
        let wrong: Vec<_> = (check(&folder).unwrap_err().iter())
            .map(|one| format!("{}: {}", one.place, one.why))
            .collect();
        let all = wrong.join("\n");
        assert!(!all.contains("older.json"), "{all}");
        let missing = all.contains("No case shows how a number was in a time.");
        assert_eq!(missing, !shows, "{all}");
    }
}

/// What a check said comes only if somebody asked, and is cut and cleaned as every word from outside.
#[test]
fn a_kind_is_asked_what_a_failed_check_said_only_if_it_has_checks() {
    let folder = example();
    fs::remove_file(folder.path().join("main.mjs")).unwrap();
    fs::write(folder.path().join("main.cjs"), RECORDS).unwrap();
    change(&folder, "artifact-type.json", |kind| {
        kind["command"] = json!(["node", "./main.cjs"]);
        let fields = kind["fields"].as_array_mut().unwrap();
        fields.push(
            json!({"name": "checks", "title": "Checks", "type": "choice",
            "values": ["none", "failed"], "perVersion": true}),
        );
        fields.push(
            json!({"name": "running", "title": "Running", "type": "number",
            "perVersion": true}),
        );
        for name in ["failed", "stopped", "not_run"] {
            fields.push(json!({"name": name, "title": name, "type": "text", "perVersion": true}));
        }
        kind["checks"] = json!({"field": "checks", "none": "none", "running": "running",
            "failed": "failed", "stopped": "stopped", "notRun": "not_run"});
    });
    let look = |why_failed: bool, says: Option<Value>| {
        let mut reading = json!({"title": "A", "version": "2", "fields": {}});
        if let Some(says) = says {
            reading["whyFailed"] = says;
        }
        let lines = json!([{"id": "a", "reading": reading}]);
        fs::write(folder.path().join("says.json"), lines.to_string()).unwrap();
        let asks = ToLook {
            id: "a".into(),
            why_failed,
            ..ToLook::default()
        };
        let kind = Kind::load(folder.path()).unwrap();
        let mut seen = asked(|ask| kind.look(ask, &[asks]).unwrap());
        (
            read(&folder.path().join("question.json")),
            seen.remove("a").unwrap(),
        )
    };
    let long = format!("line 1\nline \u{202e}2 {}", "x".repeat(7_000));
    let good = json!([{"name": "unit", "says": long}]);
    let (question, seen) = look(true, Some(good.clone()));
    assert_eq!(
        question["artifacts"],
        json!([{"id": "a", "whyFailed": true}])
    );
    let Seen::Reading(there) = seen else {
        panic!("{seen:?}");
    };
    let all = there.why_failed.unwrap();
    let [unit] = &all[..] else {
        panic!("{all:?}");
    };
    assert_eq!(unit.name, "unit");
    assert!(unit.says.starts_with("line 1\nline 2 xxx"), "{}", unit.says);
    assert!(unit.says.chars().count() <= 6_001);

    let (question, seen) = look(false, None);
    assert_eq!(question["artifacts"], json!([{"id": "a"}]));
    assert!(matches!(seen, Seen::Reading(look) if look.why_failed.is_none()));
    let (_, seen) = look(true, None);
    assert!(matches!(seen, Seen::Reading(look) if look.why_failed == Some(vec![])));

    // Whoever named the check cannot make the pull request unreadable.
    let odd = json!([{"name": " end-to-\u{202e}end\n tests ", "says": "no"},
        {"name": "\u{200b} ", "says": "no"}, {"name": "unit", "says": ""}]);
    let (_, seen) = look(true, Some(odd));
    let Seen::Reading(there) = seen else {
        panic!("{seen:?}");
    };
    let names = there.why_failed.unwrap().into_iter().map(|one| one.name);
    assert_eq!(names.collect::<Vec<_>>(), ["end-to-end tests"]);

    let refused = |asks, given: Value| {
        let (_, seen) = look(asks, Some(given.clone()));
        assert!(matches!(seen, Seen::Unknown(..)), "{given}: {seen:?}");
    };
    refused(false, good.clone());
    refused(true, json!("unit"));
    refused(
        true,
        json!([{"name": "unit", "says": "no", "repair": "now"}]),
    );
    refused(true, json!(vec![json!({"name": "unit", "says": "no"}); 9]));
    change(&folder, "artifact-type.json", |kind| {
        kind.as_object_mut().unwrap().remove("checks");
    });
    refused(true, good);
}

/// An answer about another time than the one that somebody asked for is no answer.
#[test]
fn a_kind_is_asked_how_a_number_was_only_if_it_measures() {
    let folder = example();
    fs::remove_file(folder.path().join("main.mjs")).unwrap();
    fs::write(folder.path().join("main.cjs"), RECORDS).unwrap();
    change(&folder, "artifact-type.json", |kind| {
        kind["command"] = json!(["node", "./main.cjs"]);
        kind["measures"] = json!(true);
    });
    const FROM: i64 = 1_798_185_600_000;
    let look = |measure: Option<(i64, i64)>, measured: Option<Value>| {
        let mut reading = json!({"title": "A", "version": "2", "fields": {}});
        if let Some(measured) = measured {
            reading["measured"] = measured;
        }
        let lines = json!([{"id": "a", "reading": reading}]);
        fs::write(folder.path().join("says.json"), lines.to_string()).unwrap();
        let asks = ToLook {
            id: "a".into(),
            measure,
            ..ToLook::default()
        };
        let kind = Kind::load(folder.path()).unwrap();
        let mut seen = asked(|ask| kind.look(ask, &[asks]).unwrap());
        (
            read(&folder.path().join("question.json")),
            seen.remove("a").unwrap(),
        )
    };
    let hour = Some((FROM, FROM + 3_600_000));
    let good = json!({"highest": 0.5, "lowest": 0, "samples": 9,
        "from": "2026-12-25T08:00:00.250Z", "until": "2026-12-25T09:00:00Z"});
    let (question, seen) = look(hour, Some(good.clone()));
    assert_eq!(
        question["artifacts"][0]["measure"],
        json!({"from": "2026-12-25T08:00:00.000Z", "until": "2026-12-25T09:00:00.000Z"})
    );
    let Seen::Reading(there) = seen else {
        panic!("{seen:?}");
    };
    let expected = Measured {
        highest: 0.5,
        lowest: 0.0,
        samples: 9.0,
        from: FROM + 250,
        until: FROM + 3_600_000,
    };
    assert_eq!(there.measured, Some(Measurement::Values(expected)));
    let empty = json!({"emptyUntil":"2026-12-25T09:00:00Z"});
    let (_, quiet) = look(hour, Some(empty.clone()));
    assert!(
        matches!(quiet, Seen::Reading(look) if look.measured == Some(Measurement::EmptyUntil(FROM + 3_600_000)))
    );
    let (question, seen) = look(None, None);
    assert_eq!(question["artifacts"], json!([{"id": "a"}]));
    assert!(matches!(seen, Seen::Reading(look) if look.measured.is_none()));

    let refused = |measure, given: Value| {
        let (_, seen) = look(measure, Some(given.clone()));
        assert!(matches!(seen, Seen::Unknown(..)), "{given}: {seen:?}");
    };
    refused(None, empty);
    refused(hour, json!({"emptyUntil":"2026-12-25T08:00:00Z"}));
    refused(hour, json!({"emptyUntil":"2026-12-25T09:00:01Z"}));
    let mut both = good.clone();
    both["emptyUntil"] = json!("2026-12-25T09:00:00Z");
    refused(hour, both);
    refused(None, good.clone());
    for (name, value) in [
        ("from", json!("2026-12-25T07:59:59Z")),
        ("until", json!("2026-12-25T09:00:01Z")),
        ("until", json!("2026-12-25T08:00:00Z")),
        ("until", json!("2026-02-30T08:00:00Z")),
        ("highest", json!(-1)),
        ("highest", Value::Null),
        ("samples", json!(-1)),
        ("limit", json!(1)),
    ] {
        let mut bad = good.clone();
        bad[name] = value;
        refused(hour, bad);
    }
    change(&folder, "artifact-type.json", |kind| {
        kind["measures"] = json!(false)
    });
    refused(hour, good);
}

/// Whoever moves it needs both ways, and nothing that only asks for it.
#[test]
fn a_share_names_a_way_to_give_it_and_one_to_take_it_away() {
    let folder = example();
    let share = json!({
        "field": "percent",
        "set": {"action": "set_percent", "input": "percent"},
        "off": {"when": [{"field": "percent", "atMost": 0}], "action": "set_percent", "input": {"percent": 0}}
    });
    change(&folder, "artifact-type.json", |kind| {
        kind["share"] = share.clone()
    });
    let kind = Kind::load(folder.path()).unwrap();
    let way = kind.share.unwrap();
    let now = |fields: Value| way.now(&values(fields));
    assert_eq!(now(json!({"percent": 25})), Some(25.0));
    assert_eq!(now(json!({"percent": 0})), Some(0.0));
    assert_eq!(now(json!({"state": "on"})), None);
    change(&folder, "artifact-type.json", |kind| {
        kind["actions"][0]["later"] = json!({"happened": [{"field": "state", "is": "on"}]});
    });
    assert!(Kind::load(folder.path()).is_err());
    // A schedule asks nobody for a hold.
    change(&folder, "artifact-type.json", |kind| {
        let action = kind["actions"][0].as_object_mut().unwrap();
        action.remove("later");
        action["name"] = json!("merge_more");
        for part in ["set", "off"] {
            kind["share"][part]["action"] = json!("merge_more");
        }
    });
    let said = Kind::load(folder.path()).unwrap_err().to_string();
    assert!(said.contains("counts as a merge"), "{said}");
    // The words that turn it off can be an order for a bot.
    for (says, is_fine) in [("Off", true), ("/merge", false)] {
        change(&folder, "artifact-type.json", |kind| {
            let mut tell = kind["actions"][0].clone();
            kind["actions"][0]["name"] = json!("set_percent");
            tell["name"] = json!("tell");
            tell["input"] = json!([{"name": "text", "title": "Text", "type": "text"}]);
            tell["changes"] = json!("It says so.");
            kind["actions"] = json!([kind["actions"][0], tell]);
            kind["share"]["set"]["action"] = json!("set_percent");
            kind["share"]["off"]["action"] = json!("tell");
            kind["share"]["off"]["input"] = json!({"text": says});
        });
        let loaded = Kind::load(folder.path())
            .map(|_| ())
            .map_err(|why| why.to_string());
        let no = loaded
            .as_ref()
            .is_err_and(|why| why.contains("counts as a merge"));
        assert_eq!((loaded.is_ok(), no), (is_fine, !is_fine), "{loaded:?}");
    }
}

/// Whoever cannot tell whether it is off cannot tell its share.
#[test]
fn a_flag_that_is_off_has_no_share_whatever_its_rule_says() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../artifact-types/flag-file");
    let way = Kind::load(&folder).unwrap().share.unwrap();
    let now = |fields: Value| way.now(&values(fields));
    assert_eq!(now(json!({"state": "off", "percent": 50})), Some(0.0));
    assert_eq!(now(json!({"state": "on", "percent": 50})), Some(50.0));
    assert_eq!(now(json!({"percent": 50})), None);
    assert_eq!(now(json!({"state": "on"})), None);
}

/// Whoever writes an artifact type that can tell has to show each answer, and both turns.
#[test]
fn a_kind_that_can_tell_shows_every_answer_in_its_cases() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        kind["contains"] = json!(true)
    });
    let why = why(&folder);
    for needs in [
        "answer yes",
        "answer no",
        "answer cannot_tell",
        "change.arrived",
        "change.left",
    ] {
        assert!(why.contains(needs), "{needs}: {why}");
    }
}

#[test]
fn only_an_action_with_a_later_outcome_can_say_that_it_only_asked() {
    let folder = example();
    fs::remove_file(folder.path().join("main.mjs")).unwrap();
    fs::write(folder.path().join("main.cjs"), RECORDS).unwrap();
    let says = json!([{"did": {"says": "It waits in line.", "asked": true}}]);
    fs::write(folder.path().join("says.json"), says.to_string()).unwrap();
    let input = Values::from([("percent".into(), Plain::Number(25.0))]);
    let act = Act {
        artifact: "a",
        version: "1",
        action: "set_percent",
        input: &input,
        operation: "op-1",
        settings: &Values::new(),
        merges: false,
    };
    change(&folder, "artifact-type.json", |kind| {
        kind["command"] = json!(["node", "./main.cjs"]);
    });
    let kind = Kind::load(folder.path()).unwrap();
    let (acted, _) = asked(|ask| kind.act(ask, &act));
    assert!(matches!(acted, Acted::Unsure(why) if why.contains("needs later")));
    change(&folder, "artifact-type.json", |kind| {
        kind["actions"][0]["later"] = json!({"happened": [{"field": "state", "is": "on"}]});
    });
    let kind = Kind::load(folder.path()).unwrap();
    assert_eq!(kind.actions[0].later.as_ref().unwrap().minutes, 60);
    let (acted, _) = asked(|ask| kind.act(ask, &act));
    assert!(matches!(acted, Acted::Did { asked: true, .. }), "{acted:?}");
}

#[test]
fn finding_one_gives_its_lasting_name() {
    let folder = example();
    let place = folder.path().join("menu.switch.json");
    fs::write(&place, r#"{"title":"Menu","on":true,"percent":1}"#).unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let text = place.display().to_string();
    assert!(kind.may_know(&text) && !kind.may_know("https://example.com/1"));
    let found = asked(|ask| kind.find(ask, &text).unwrap());
    let id = place.canonicalize().unwrap().display().to_string();
    assert!(matches!(found, Find::Found(one) if one.id == id && one.title == "Menu"));
    let loaded = load_kinds(&[folder.path().into()]);
    assert_eq!(loaded.ready.len(), 1);
    assert_eq!(value_of(&json!([1])), None);
}

#[test]
fn a_kind_that_says_something_else_than_its_cases_does_not_fit() {
    let folder = example();
    change(&folder, "cases/act.json", |case| {
        case["steps"][0]["filesAfter"]["menu.switch.json"]["percent"] = 26.into()
    });
    assert!(
        why(&folder).starts_with("cases/act.json, step 1: the file menu.switch.json differ"),
        "{}",
        why(&folder)
    );

    let folder = example();
    change(&folder, "cases/news.json", |case| {
        case["steps"][2]["events"] = json!(["changed"])
    });
    assert!(why(&folder).contains("half_way"));

    let folder = example();
    change(&folder, "cases/find.json", |case| {
        case["steps"][0]["ask"]["now"] = true.into()
    });
    assert!(why(&folder).contains("no question of Orchard"));

    let folder = example();
    change(&folder, "cases/act.json", |case| {
        case["steps"][0]["ask"]["account"] = "kim".into()
    });
    assert!(why(&folder).contains("only act hears of the account"));

    let folder = example();
    change(&folder, "cases/act.json", |case| {
        case["steps"].as_array_mut().unwrap().truncate(3);
    });
    let why = why(&folder);
    assert!(
        why.contains("set_percent is refused for an older version")
            && why.contains("`did_it` for set_percent without a trace"),
        "{why}"
    );
}

fn change_program(folder: &TempDir, change: impl FnOnce(&str) -> String) {
    let program = folder.path().join("main.mjs");
    let before = fs::read_to_string(&program).unwrap();
    let after = change(&before);
    assert_ne!(before, after);
    fs::write(program, after).unwrap();
}

#[test]
fn a_case_names_an_entry_that_it_has_read() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        let about = json!({"name": "about", "title": "Because of", "type": "text", "optional": true, "entries": ["remark"]});
        kind["actions"][0]["input"]
            .as_array_mut()
            .unwrap()
            .push(about);
    });
    check(&folder).unwrap();
    let steps = read(&folder.path().join("cases/act.json"))["steps"].clone();
    // The version leaves remarks out, so the program does the same as in the case without one.
    let with = |about: &str, looks: bool| {
        change(&folder, "cases/act.json", |case| {
            case["steps"] = steps.clone();
            let mut act = steps[0].clone();
            let remarks = json!([{"id": "r1", "by": {"id": "kim", "name": "Kim"}, "text": "Why?"}]);
            act["files"]["menu.switch.json"]["remarks"] = remarks.clone();
            act["filesAfter"]["menu.switch.json"]["remarks"] = remarks;
            act["ask"]["input"]["about"] = about.into();
            let look = json!({
                "files": act["files"],
                "ask": {"question": "look", "artifacts": [{"id": act["ask"]["artifact"]["id"]}]},
                "answers": [{"id": act["ask"]["artifact"]["id"], "reading": {
                    "title": "New menu", "version": act["ask"]["artifact"]["version"],
                    "fields": {"state": "on", "percent": 10, "owner": "Kim", "test": null},
                    "entries": [{"id": "r1", "type": "remark", "by": {"id": "kim", "name": "Kim"}, "text": "Why?"}],
                    "data": {"history": []},
                }}],
            });
            let steps = case["steps"].as_array_mut().unwrap();
            steps[0] = act;
            if looks {
                steps.insert(0, look);
            }
        });
    };
    with("r1", true);
    assert_eq!(check(&folder).map_err(|_| why(&folder)), Ok((6, 21)));
    with("r9", true);
    let refused = why(&folder);
    assert!(
        refused.starts_with("cases/act.json, step 2: Because of names nothing"),
        "{refused}"
    );
    // Without a look nobody knows what is there.
    with("r9", false);
    assert_eq!(check(&folder).map_err(|_| why(&folder)), Ok((6, 20)));

    // What the program proposes in a moment names one that is there too.
    change_program(&folder, |text| {
        text.replace("{ percent: 10 }", r#"{ percent: 10, about: "r1" }"#)
    });
    let moment = read(&folder.path().join("cases/moment.json"));
    let look_twice = |remarks: Value, again: bool, more: bool| {
        change(&folder, "cases/moment.json", |case| {
            *case = moment.clone();
            let steps = case["steps"].as_array_mut().unwrap();
            let mut moment = steps.pop().unwrap();
            moment["answers"][0]["proposals"][0]["input"]["about"] = "r1".into();
            let file = &mut moment["files"]["menu.switch.json"];
            file["remarks"] = remarks.clone();
            let mut entries = remarks;
            for one in entries.as_array_mut().unwrap() {
                one["type"] = "remark".into();
            }
            let reading = json!({
                "title": "New menu", "version": moment["ask"]["artifact"]["version"],
                "fields": {"state": "on", "percent": 0, "owner": "Kim", "test": null},
                "entries": entries, "data": {"history": []},
            });
            let id = &moment["ask"]["artifact"]["id"];
            let look = json!({
                "files": moment["files"],
                "ask": {"question": "look", "artifacts": [{"id": id}]},
                "answers": [{"id": id, "reading": reading}],
            });
            let mut cut = look.clone();
            let file = &mut cut["files"]["menu.switch.json"];
            file["remarks"] = json!([]);
            file["cut"] = more.into();
            let reading = &mut cut["answers"][0]["reading"];
            reading["entries"] = json!([]);
            if more {
                reading["more"] = true.into();
                cut["events"] = json!(["gap"]);
            }
            *steps = match again {
                true => vec![look, cut, moment],
                false => vec![look, moment],
            };
        });
    };
    let look = |remarks: Value| look_twice(remarks, false, false);
    look(json!([{"id": "r1", "by": {"id": "kim", "name": "Kim"}, "text": "Why?"}]));
    assert_eq!(check(&folder).map_err(|_| why(&folder)), Ok((6, 21)));
    look(json!([]));
    let refused = why(&folder);
    assert!(
        refused.contains("cases/moment.json, step 2")
            && refused.contains("Because of names nothing"),
        "{refused}"
    );

    // An older one stays there until a whole reading leaves it out.
    change_program(&folder, |text| {
        text.replace("test, last, ...own", "test, last, cut, ...own")
            .replace(
                "reading: {",
                "reading: { ...(file.all.cut && { more: true }),",
            )
    });
    let remark = json!([{"id": "r1", "by": {"id": "kim", "name": "Kim"}, "text": "Why?"}]);
    look_twice(remark.clone(), true, true);
    assert_eq!(check(&folder).map_err(|_| why(&folder)), Ok((6, 22)));
    look_twice(remark, true, false);
    assert!(why(&folder).contains("Because of names nothing"));
}

/// Asks the outside with `fetch`, and says what it got as the title.
const FETCHES: &str = r#"
import { readFileSync } from "node:fs";
const asked = JSON.parse(readFileSync(0, "utf8"));
const at = (url) => `${process.env.ORCHARD_OUTSIDE}/${url}`;
const [one, other] = await Promise.all([
  fetch(at("https://api.example.com/items/7?part=1")).then((r) => r.json()),
  fetch(at("https://api.example.com/items"), { method: "POST", body: JSON.stringify({ a: 1 }) }),
]);
console.log(JSON.stringify({ found: { id: asked.text, title: `${one.title} ${other.status} ${other.headers.get("x-left")}` } }));
console.log('{"done":true}');
"#;

#[test]
fn requests_to_the_outside_are_the_recorded_ones() {
    let folder = example();
    fs::write(folder.path().join("main.mjs"), FETCHES).unwrap();
    for file in ["act", "moment", "news", "test-again", "unknown"] {
        fs::remove_file(folder.path().join(format!("cases/{file}.json"))).unwrap();
    }
    let outside = json!([
        {"url": "https://api.example.com/items/7?part=1", "status": 200, "body": {"title": "Seven"}},
        {"method": "POST", "url": "https://api.example.com/items", "sends": {"a": 1.0}, "status": 403, "headers": {"x-left": "4"}},
    ]);
    change(&folder, "cases/find.json", |case| {
        *case = json!({"why": "Two at once", "steps": [{
            "outside": outside,
            "ask": {"question": "find", "text": "{folder}"},
            "answers": [{"found": {"id": "{folder}", "title": "Seven 403 4"}}],
        }]});
    });
    // Every case fits, so what is left is what nobody recorded.
    let missing = why(&folder);
    assert!(
        missing.starts_with("cases: No case shows a reading."),
        "{missing}"
    );

    change(&folder, "cases/find.json", |case| {
        let outside = &mut case["steps"][0]["outside"];
        outside[1]["sends"] = json!({"a": 2});
    });
    let differs = why(&folder);
    assert!(
        differs.contains(r#"sent POST https://api.example.com/items with {"a":1}, which"#),
        "{differs}"
    );
    assert!(
        differs.contains(r#"did not send POST https://api.example.com/items with {"a":2}."#),
        "{differs}"
    );
}

/// Nobody would see it change, so nothing may run from there.
#[test]
fn a_kind_has_nothing_that_its_files_do_not_show() {
    let folder = example();
    for hidden in ["./.git/main.mjs", "./.DS_Store", "./.Git/main.mjs"] {
        change(&folder, "artifact-type.json", |kind| {
            kind["command"] = json!(["node", hidden])
        });
        let why = Kind::load(folder.path()).unwrap_err().to_string();
        assert!(why.contains("command may not name"), "{why}");
    }
    let folder = example();
    let kind = Kind::load(folder.path()).unwrap();
    let before = kind.files().unwrap();
    // Somebody opened the folder in the Finder.
    fs::write(folder.path().join(".DS_Store"), "one").unwrap();
    assert_eq!(kind.files().unwrap(), before);
    // In a worktree it is a file.
    fs::write(folder.path().join(".git"), "gitdir: elsewhere").unwrap();
    let why = kind.files().unwrap_err().to_string();
    assert!(why.contains("has .git at its top"), "{why}");
    assert!(Kind::load(folder.path()).is_err());
}

#[test]
fn no_text_of_a_program_gets_through_with_a_secret_in_it() {
    let folder = example();
    let program = r#"
        const secret = "made-up-secret";
        const says = (one) => console.log(JSON.stringify(one));
        console.error("It sent " + secret);
        says({ id: "a", unknown: "The server refused " + secret });
        says({ id: "b", reading: { title: secret, version: "1", fields: { owner: secret },
            entries: [{ id: "1", type: "remark", text: "Look: " + secret }], data: { [secret]: [secret] } } });
        says({ done: true });
    "#;
    fs::write(folder.path().join("main.mjs"), program).unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let ids = asking(["a", "b"]);
    let seen = |hide: &(dyn Fn(&str) -> String + Sync)| {
        asked(|ask| format!("{:?}", kind.look(Ask { hide, ..ask }, &ids).unwrap()))
    };
    assert_eq!(
        seen(&|text| text.into()).matches("made-up-secret").count(),
        6
    );
    let hidden = seen(&|text| text.replace("made-up-secret", "(a token)"));
    assert_eq!(hidden.matches("(a token)").count(), 6, "{hidden}");
    let input = BTreeMap::new();
    let act = Act {
        artifact: "a",
        version: "v",
        action: "set_percent",
        input: &input,
        operation: "op-1",
        settings: &Values::new(),
        merges: false,
    };
    let hide = |text: &str| text.replace("made-up-secret", "(a token)");
    let (_, log) = asked(|ask| kind.act(Ask { hide: &hide, ..ask }, &act));
    assert_eq!(log.trim(), "It sent (a token)");
}

/// Orchard asks every question once, and this is each byte that the program got.
fn heard(kind: &Kind, over: Option<&str>) -> Vec<String> {
    let over = over.map(|text| read_override(kind, text).unwrap());
    let here = resolve(kind.says(), over.as_ref(), Place::Everywhere);
    let percent = Values::from([("percent".into(), Plain::Number(25.0))]);
    let action = here.action("set_percent").unwrap();
    let act = Act {
        artifact: "a",
        version: "1",
        action: &action.runs,
        input: &action.sent(&percent, "1").unwrap(),
        operation: "op-1",
        settings: &here.settings,
        merges: false,
    };
    let at = AtMoment {
        id: "moment-1",
        moment: Moment::TaskDone,
        at: "2026-12-25T08:00:00Z",
        task: ("t", "Task"),
        phase: None,
        commit: None,
        artifact: "a",
        version: "1",
        settings: &here.settings,
    };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("heard");
    let env = [
        ("PATH".into(), std::env::var("PATH").unwrap()),
        ("HEARD".into(), file.display().to_string()),
    ];
    let to_look = |settings: &Values| ToLook {
        id: "a".into(),
        settings: settings.clone(),
        follow: vec![],
        contains: vec![],
        measure: None,
        logs: None,
        exact_account: false,
        diff: None,
        why_failed: false,
    };
    let asked = |asks: &dyn Fn(Ask<'_>)| {
        asked(|ask| asks(Ask { env: &env, ..ask }));
        let all = fs::read_to_string(&file).unwrap();
        fs::remove_file(&file).unwrap();
        all
    };
    vec![
        asked(&|ask| drop(kind.look(ask, &[to_look(&here.settings)]))),
        asked(&|ask| drop(kind.act(ask, &act))),
        asked(&|ask| drop(kind.did_it(ask, &act))),
        asked(&|ask| drop(kind.at_moment(ask, &at))),
    ]
}

#[test]
fn only_a_kind_that_has_settings_hears_of_them() {
    let folder = example();
    let keeps_it = "import { readFileSync, writeFileSync } from 'node:fs'; \
                    writeFileSync(process.env.HEARD, readFileSync(0))";
    fs::write(folder.path().join("main.mjs"), keeps_it).unwrap();
    let from_before = [
        r#"{"artifacts":[{"id":"a"}],"format":1,"question":"look"}"#,
        r#"{"action":"set_percent","artifact":{"id":"a","version":"1"},"format":1,"input":{"percent":25},"operation":"op-1","question":"act"}"#,
        r#"{"action":"set_percent","artifact":{"id":"a","version":"1"},"format":1,"input":{"percent":25},"operation":"op-1","question":"did_it"}"#,
        r#"{"artifact":{"id":"a","version":"1"},"format":1,"moment":{"at":"2026-12-25T08:00:00Z","id":"moment-1","name":"task_done","task":{"id":"t","title":"Task"}},"question":"moment"}"#,
    ]
    .map(|line| format!("{line}\n"));
    let kind = Kind::load(folder.path()).unwrap();
    let over =
        |defaults: Value| json!({"format": 1, "kind": kind.name, "defaults": defaults}).to_string();
    assert_eq!(heard(&kind, None), from_before);
    let titles = over(
        json!({"actions": {"set_percent": {"title": "Reach more", "says": "Slowly."}},
        "fields": {"percent": {"title": "Reached"}}}),
    );
    assert_eq!(heard(&kind, Some(&titles)), from_before);

    change(&folder, "artifact-type.json", |kind| {
        kind["settings"] =
            json!([{"name": "column", "title": "Column", "type": "text", "value": "Review"}]);
    });
    let with_settings = Kind::load(folder.path()).unwrap();
    let column = over(json!({"settings": {"column": "QA"}}));
    for line in heard(&with_settings, Some(&column)) {
        let line: Value = serde_json::from_str(&line).unwrap();
        let holds = line.get("artifacts").map_or(&line, |all| &all[0]);
        assert_eq!(holds["settings"], json!({"column": "QA"}), "{line}");
    }
}

#[test]
fn a_kind_cannot_report_success_without_asking() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        for action in kind["actions"].as_array_mut().unwrap() {
            action["asksBefore"] = true.into();
        }
    });
    fs::write(
        folder.path().join("main.mjs"),
        r#"console.log('{"did":{"says":"Sent."}}\n{"done":true}')"#,
    )
    .unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let act = Act {
        artifact: "a",
        version: "1",
        action: "set_percent",
        input: &Values::new(),
        operation: "op-1",
        settings: &Values::new(),
        merges: false,
    };
    let (acted, _) = asked(|ask| kind.act_checked(ask, &act, None, &mut |_| panic!("never asked")));
    assert!(matches!(acted,Acted::Refused(why) if why.contains("never asked")));
}

/// It is another answer than a refusal, because Orchard remembers it.
#[test]
fn only_a_kind_with_a_merge_says_that_somebody_holds_it() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        kind["actions"][0]["asksBefore"] = true.into();
    });
    let says = r#"console.log('{"held":"the label"}\n{"done":true}')"#;
    fs::write(folder.path().join("main.mjs"), says).unwrap();
    let (input, settings) = (Values::new(), Values::new());
    let act = Act {
        artifact: "a",
        version: "1",
        action: "set_percent",
        input: &input,
        operation: "op-1",
        settings: &settings,
        merges: true,
    };
    let says = |folder: &tempfile::TempDir| {
        let kind = Kind::load(folder.path()).unwrap();
        asked(|ask| kind.act_checked(ask, &act, None, &mut |_| panic!("it asked"))).0
    };
    let acted = says(&folder);
    assert!(matches!(acted, Acted::Refused(_)), "{acted:?}");
    change(&folder, "artifact-type.json", |kind| {
        let fields = kind["fields"].as_array_mut().unwrap();
        fields.push(json!({"name": "held", "title": "Held", "type": "yes_no"}));
        kind["merge"] = json!({"hold": "held", "heldBy": "owner",
            "unopposed": [{"field": "percent", "atMost": 0}],
            "checked": [{"field": "test", "is": "passed"}],
            "reviewed": [{"field": "test", "is": "passed"}]});
    });
    assert_eq!(says(&folder), Acted::Held("the label".into(), None));
    let newer = r#"console.log('{"held":{"says":"the label","version":"2"}}\n{"done":true}')"#;
    fs::write(folder.path().join("main.mjs"), newer).unwrap();
    assert_eq!(
        says(&folder),
        Acted::Held("the label".into(), Some("2".into()))
    );
}

#[test]
fn a_program_that_ends_before_it_asked_says_how_it_ended() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        for action in kind["actions"].as_array_mut().unwrap() {
            action["asksBefore"] = true.into();
        }
    });
    fs::write(folder.path().join("main.mjs"), "process.exit(3)").unwrap();
    let kind = Kind::load(folder.path()).unwrap();
    let act = Act {
        artifact: "a",
        version: "1",
        action: "set_percent",
        input: &Values::new(),
        operation: "op-1",
        settings: &Values::new(),
        merges: false,
    };
    let (acted, _) = asked(|ask| kind.act_checked(ask, &act, None, &mut |_| panic!("it asked")));
    let Acted::Refused(why) = acted else {
        panic!("{acted:?}");
    };
    assert!(why.contains("exit status: 3"), "{why}");
}

#[test]
fn the_same_words_only_count_as_a_refusal_when_the_program_refused() {
    let folder = example();
    change(&folder, "artifact-type.json", |kind| {
        for action in kind["actions"].as_array_mut().unwrap() {
            action["asksBefore"] = true.into();
        }
    });
    let act = Act {
        artifact: "a",
        version: "1",
        action: "set_percent",
        input: &Values::new(),
        operation: "op-1",
        settings: &Values::new(),
        merges: true,
    };
    for (answer, by_program) in [
        (r#"{"refused":"The last check failed."}"#, true),
        (r#"{"mayI":true}"#, false),
    ] {
        let program = format!(r#"console.log('{answer}\n{{"done":true}}')"#);
        fs::write(folder.path().join("main.mjs"), program).unwrap();
        let kind = Kind::load(folder.path()).unwrap();
        let (acted, _, refused) = asked(|ask| {
            kind.act_observed(ask, &act, None, None, &mut |_| {
                Err("The last check failed.".into())
            })
        });
        assert_eq!(acted, Acted::Refused("The last check failed.".into()));
        assert_eq!(refused, by_program);
    }
}

#[test]
fn only_the_one_description_that_was_read_can_be_approved() {
    let folder = example();
    let new = folder.path().join("artifact-type.json");
    let old = folder.path().join("kind.json");
    let read = Kind::load(folder.path()).unwrap();
    fs::copy(&new, &old).unwrap();
    assert!(Kind::load(folder.path()).is_err());
    assert!(read.files().is_err());
    fs::remove_file(&new).unwrap();
    assert!(read.files().is_err());
    let previous = Kind::load(folder.path()).unwrap();
    assert!(previous.files().is_ok());
    fs::write(&old, "{}").unwrap();
    assert!(previous.files().is_err());
}
