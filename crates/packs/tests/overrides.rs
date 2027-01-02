// Guards rights: who may trigger an action, and what an override may not say
// Runs with: artifact-types
// In Orchard: yes
//! What an override may say, against the artifact type for pull requests.
#![cfg(unix)]

use std::{fs, path::Path};

use orchard_core::{
    artifact::Value as Plain,
    effective::{Place, resolve},
};
use orchard_packs::{Kind, NoFit, parse_override, read_override, rests};
use serde_json::{Value, json};

fn read(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(path)).unwrap()
}

fn pull_request() -> Kind {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Kind::load(&root.join("artifact-types/pull-request")).unwrap()
}

fn jira_ticket() -> Kind {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Kind::load(&root.join("artifact-types/jira-ticket")).unwrap()
}

fn refused(text: &str) -> Vec<NoFit> {
    read_override(&pull_request(), text).unwrap_err()
}

const WHOLE: &str = r#"{
  "format": 1,
  "kind": "orchard/pull-request",
  "defaults": { "actions": {
    "run_ci": { "title": "Run CI", "does": "comment", "with": { "text": "/ci run" } },
    "merge": { "does": "comment", "with": { "text": "/merge" },
      "who": { "may": "worker", "conditions": [{ "field": "approvals", "atLeast": 1 }], "everyHours": 2 } },
    "close": { "hide": true },
    "create": { "starts": { "draft": true } }
  } },
  "places": { "github.com/acme/handbook": { "actions": { "merge": { "does": "merge" }, "create": { "hide": true } } } }
}"#;

#[test]
fn a_whole_override_fits() {
    let kind = pull_request();
    let over = read_override(&kind, WHOLE).unwrap();
    let names = |place| -> Vec<(String, String)> {
        let all = resolve(kind.says(), Some(&over), place).actions;
        all.into_iter().map(|one| (one.name, one.runs)).collect()
    };
    let has = |all: &[(String, String)], name: &str, runs: &str| {
        all.contains(&(name.to_owned(), runs.to_owned()))
    };
    let everywhere = names(Place::Everywhere);
    assert!(has(&everywhere, "merge", "comment") && has(&everywhere, "run_ci", "comment"));
    assert!(!everywhere.iter().any(|(name, _)| name == "close"));
    assert!(has(
        &names(Place::At("github.com/Acme/Handbook")),
        "merge",
        "merge"
    ));
    let creates = |place| resolve(kind.says(), Some(&over), place).creates;
    let begins = creates(Place::Everywhere).unwrap().starts;
    assert_eq!(begins["draft"], Plain::YesNo(true));
    assert_eq!(creates(Place::At("github.com/acme/handbook")), None);
}

#[test]
fn an_override_that_is_refused_names_the_line_and_the_reason() {
    let all: Vec<Value> =
        serde_json::from_str(&read("contracts/artifact/overrides/refused.json")).unwrap();
    assert!(all.len() > 20);
    for one in all {
        let mut text = json!({"format": 1, "artifactType": "orchard/pull-request", "defaults": {"actions": {"close": {"hide": true}}}});
        for (key, value) in one["change"].as_object().unwrap() {
            text[key] = value.clone();
        }
        let wrong = refused(&text.to_string());
        let at = one["at"].as_str().unwrap();
        assert!(wrong[0].at.starts_with(at), "{one}: {wrong:?}");
        assert!(!wrong[0].why.is_empty());
    }
    let line = refused(&WHOLE.replace("\"/merge\"", "7"));
    assert_eq!(line[0].at, "Line 6, defaults, actions, merge");
    assert_eq!(line[0].why, "`text` cannot be this value.");
    let unknown = refused(&WHOLE.replace("\"hide\"", "\"always\""));
    assert!(
        unknown[0].at == "Line 8" && unknown[0].why.contains("always"),
        "{unknown:?}"
    );
    let twice = refused(&WHOLE.replace("\"close\"", "\"run_ci\""));
    assert_eq!(twice[0].at, "Line 8, defaults, actions, run_ci");
    let list = refused(&WHOLE.replace("{ \"hide\": true }", "[true]"));
    assert_eq!(list[0].at, "Line 8");
    let large = refused(&format!("{WHOLE}{}", " ".repeat(64 * 1024)));
    assert!(large[0].why.contains("64 KiB"));
    let acme = read("contracts/artifact/overrides/acme.json");
    let acme = parse_override(&pull_request().name, &acme).unwrap();
    assert_eq!(rests(&pull_request(), &acme), []);
}

#[test]
fn what_acme_does_differently_with_its_tickets_fits() {
    let kind = jira_ticket();
    let over = read_override(&kind, &read("contracts/artifact/overrides/jira-acme.json")).unwrap();
    let to = |place| {
        let all = resolve(kind.says(), Some(&over), place).actions;
        let one = all.into_iter().find(|one| one.name == "hand_to_review");
        let one = one.unwrap();
        assert!(one.runs == "move" && one.inputs.is_empty() && one.rests.is_none());
        one.fixed[0].1.clone()
    };
    assert_eq!(
        to(Place::At("acme.atlassian.net/SHOP")),
        Plain::Text("Code Review".into())
    );
    assert_eq!(
        to(Place::At("acme.atlassian.net/KITCHEN")),
        Plain::Text("Tasting".into())
    );
}

#[test]
fn what_the_kind_lost_rests_and_the_text_stays_readable() {
    let mut kind = pull_request();
    kind.actions.retain(|one| one.name != "comment");
    let over = parse_override(&kind.name, WHOLE).unwrap();
    let all = rests(&kind, &over);
    let at: Vec<_> = all.iter().map(|one| one.at.join(".")).collect();
    assert_eq!(at, ["defaults.actions.merge", "defaults.actions.run_ci"]);
    kind.place = None;
    assert_eq!(rests(&kind, &over).last().unwrap().at, ["places"]);
}

#[test]
fn a_condition_that_the_kind_lost_lets_one_action_rest() {
    let mut kind = pull_request();
    kind.fields.retain(|one| one.field.name != "approvals");
    let over = parse_override(&kind.name, WHOLE).unwrap();
    for place in [Place::Everywhere, Place::Unknown] {
        let all = resolve(kind.says(), Some(&over), place).actions;
        let rests = all.iter().filter(|one| one.rests.is_some());
        let rests: Vec<_> = rests.map(|one| &*one.name).collect();
        assert_eq!(rests, ["merge"]);
    }
    let all = rests(&kind, &over);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].at.join("."), "defaults.actions.merge");
    assert!(all[0].why.contains("approvals"), "{all:?}");
}

#[test]
fn an_existing_override_still_selects_only_its_own_artifact_type() {
    let kind = pull_request();
    let new = WHOLE.replace("\"kind\"", "\"artifactType\"");
    assert!(read_override(&kind, WHOLE).is_ok());
    assert!(read_override(&kind, &new).is_ok());
    let both = new.replacen('{', "{\"kind\": \"other/ticket\",", 1);
    assert!(read_override(&kind, &both).is_err());
    assert!(read_override(&jira_ticket(), WHOLE).is_err());
}
