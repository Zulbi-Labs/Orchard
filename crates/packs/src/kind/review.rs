//! Display evidence has a closed vocabulary and no place in rule evaluation.

use super::*;
use orchard_core::artifact::{check_review, check_state};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Supports {
    pub family: String,
    #[serde(default, deserialize_with = "crate::not_null")]
    pub form: Option<String>,
    #[serde(default, deserialize_with = "crate::an_object")]
    pub state: Option<State>,
    #[serde(default, deserialize_with = "crate::not_null")]
    pub basis: Option<String>,
    #[serde(default, deserialize_with = "parts")]
    pub parts: Vec<String>,
}

fn parts<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<String>, D::Error> {
    let names = Vec::<String>::deserialize(de)?;
    if names.is_empty() {
        return Err(serde::de::Error::custom("parts cannot be empty"));
    }
    Ok(names)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub field: String,
    #[serde(default, rename = "final")]
    pub terminal: Vec<String>,
    #[serde(default, deserialize_with = "crate::not_null")]
    pub again: Option<String>,
}

impl Supports {
    pub(super) fn check(&self, fields: &[Titled]) -> Checked {
        let forms: &[&str] = match self.family.as_str() {
            "change_request" => &["pull_request"],
            "work_item" => &["ticket", "incident"],
            "configuration" => &["feature_flag"],
            "conversation" | "log_source" | "rollout_plan" | "rollout" | "custom" => &[],
            _ => return Err("unknown artifact family".into()),
        };
        ensure(
            self.form.as_deref().is_none_or(|f| forms.contains(&f)),
            || "form does not fit family".into(),
        )?;
        if let Some(state) = &self.state {
            check_names("final", state.terminal.iter())?;
            check_state(
                fields,
                &state.field,
                &state.terminal,
                state.again.as_deref(),
            )?;
        }
        check_names("parts", self.parts.iter())?;
        for name in &self.parts {
            shape(name)?;
        }
        if let Some(name) = &self.basis {
            ensure(
                self.parts.iter().any(|p| p == "diff")
                    && fields
                        .iter()
                        .any(|f| f.field.name == *name && f.field.of == Type::Text),
                || "basis needs diff and a text field".into(),
            )?;
        }
        Ok(())
    }
}

impl Kind {
    pub fn supports_part(&self, name: &str) -> bool {
        self.supports
            .as_ref()
            .is_some_and(|s| s.parts.iter().any(|p| p == name))
    }
    pub(super) fn state_field(&self) -> Option<&str> {
        Some(&self.supports.as_ref()?.state.as_ref()?.field)
    }

    pub(super) fn details(
        &self,
        asked: &ToLook,
        version: &str,
        fields: &Values,
        entries: &BTreeSet<String>,
        details: Option<&Json>,
    ) -> Result<Option<String>, String> {
        let supports = self.supports.as_ref();
        let again = supports
            .and_then(|s| s.state.as_ref()?.again.as_ref())
            .and_then(|name| fields.get(name));
        if let Some(wanted) = &asked.diff {
            ensure(self.supports_part("diff") && version == wanted, || {
                "wrong diff version".into()
            })?;
        }
        let mut targets = vec![];
        let mut discussion = vec![];
        if let Some(given) = details {
            let parts = fields_of(given, &["parts"])?
                .get("parts")
                .and_then(Json::as_object)
                .filter(|o| !o.is_empty())
                .ok_or("missing parts")?;
            for (name, part) in parts {
                ensure(self.supports_part(name), || "undeclared part".into())?;
                ensure(name != "diff" || asked.diff.is_some(), || {
                    "unrequested diff".into()
                })?;
                let object = fields_of(part, &["status", "items"])?;
                let items = match (
                    text_of(object.get("status"), "status")?,
                    object.get("items"),
                ) {
                    ("unknown" | "unsupported" | "denied", None) => continue,
                    ("partial" | "complete", Some(Json::Array(all))) => all,
                    _ => return Err("items do not fit part status".into()),
                };
                let max = if matches!(name.as_str(), "progress" | "targeting") {
                    1
                } else {
                    200
                };
                count(name, items.len(), usize::from(name == "targeting"), max)?;
                for item in items {
                    check_item(name, item)?;
                    if item.get("testMerge").is_some() {
                        let base = supports
                            .and_then(|s| s.basis.as_ref())
                            .and_then(|key| fields.get(key));
                        ensure(
                            item.get("version").is_some()
                                && !version.is_empty()
                                && matches!(base, Some(Value::Text(base)) if !base.trim().is_empty()),
                            || "a test merge needs the commit, head and basis".into(),
                        )?;
                    }
                    if let Some(id) = item.get("entry").and_then(Json::as_str) {
                        discussion.push(id);
                    }
                    if name == "targets" {
                        targets.push(text_of(item.get("id"), "id")?);
                    }
                }
            }
        }
        check_review(again, targets.into_iter(), discussion.into_iter(), entries)?;
        Ok(details.map(Json::to_string))
    }
}

pub(super) fn subject(value: &Json) -> Checked {
    let object = fields_of(value, &["type", "id"])?;
    ensure(
        matches!(text_of(object.get("type"), "type")?, "team" | "person"),
        || "unknown recipient".into(),
    )?;
    line_of(object.get("id"), "id", 200)?;
    Ok(())
}

struct Shape {
    allowed: &'static [&'static str],
    required: &'static [&'static str],
}

fn shape(part: &str) -> Result<Shape, String> {
    let (allowed, required): (&[&str], &[&str]) = match part {
        "checks" => (
            &["id", "title", "result", "version", "required", "testMerge"],
            &["title", "result"],
        ),
        "votes" => (
            &["voter", "voterType", "version", "vote", "counts", "title"],
            &["vote"],
        ),
        "reviewers" => (&["subject", "requested", "required"], &["subject"]),
        "discussion" => (&["entry"], &["entry"]),
        "diff" => (&["path", "patch"], &["patch"]),
        "targets" => (
            &["id", "version", "effects", "summary", "application"],
            &["id"],
        ),
        "stages" => (&["id", "stage", "percent", "title"], &[]),
        "stage_choices" => (&["stage", "title", "percent"], &["stage"]),
        "targeting" => (
            &[
                "scope", "revision", "variant", "stage", "percent", "summary", "reaches",
            ],
            &["reaches"],
        ),
        "progress" => (
            &[
                "controller",
                "plan",
                "planVersion",
                "current",
                "next",
                "waitingFor",
                "observedAt",
            ],
            &[],
        ),
        _ => return Err("unknown part".into()),
    };
    Ok(Shape { allowed, required })
}

fn check_item(part: &str, item: &Json) -> Checked {
    let shape = shape(part)?;
    let object = fields_of(item, shape.allowed)?;
    ensure(
        !object.is_empty() && shape.required.iter().all(|name| object.contains_key(*name)),
        || format!("missing value in {part}"),
    )?;
    if part == "stages" {
        ensure(object.keys().any(|k| k != "id"), || {
            "stage needs a title, stage or percent".into()
        })?;
    }
    for (name, value) in object {
        let word = |allowed: &[&str]| value.as_str().is_some_and(|s| allowed.contains(&s));
        let valid = match name.as_str() {
            "result" => word(&[
                "waiting", "running", "passed", "failed", "skipped", "stopped", "unknown",
            ]),
            "voterType" => object.contains_key("voter") && word(&["person", "team", "app"]),
            "vote" => word(&["approved", "opposed", "commented", "withdrawn", "unknown"]),
            "counts" | "required" => word(&["yes", "no", "unknown"]),
            "application" => word(&["pending", "applied", "failed", "unknown"]),
            "requested" => value.is_boolean(),
            "testMerge" => value == true,
            "subject" => subject(value).is_ok(),
            "effects" => {
                let mut seen = BTreeSet::new();
                value.as_array().is_some_and(|all| {
                    !all.is_empty()
                        && all.iter().all(|v| {
                            matches!(
                                v.as_str(),
                                Some("metadata" | "targeting" | "content" | "other" | "unknown")
                            ) && seen.insert(v.as_str())
                        })
                })
            }
            "percent" if part == "stage_choices" => word(&["allowed", "required", "forbidden"]),
            "percent" => number(value).is_some_and(|n| (0.0..=100.0).contains(&n)),
            "reaches" => word(&["nobody", "some", "everyone", "unknown"]),
            "observedAt" => changed_at(value).is_ok(),
            "patch" => value
                .as_str()
                .is_some_and(|s| (1..=TEXT).contains(&s.chars().count())),
            _ => line_of(Some(value), name, 200).is_ok(),
        };
        ensure(valid, || format!("bad {name} in {part}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Json {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../contracts/artifact/readings")
            .join(format!("{name}.json"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn load(value: &Json) -> Result<Kind, String> {
        let folder = tempfile::tempdir().unwrap();
        Kind::of(
            serde_json::from_value(value.clone()).map_err(|e| e.to_string())?,
            Folder::open(folder.path()).unwrap(),
            (FILE, value.to_string()),
        )
    }

    #[test]
    fn review_recordings() {
        for name in [
            "github",
            "pull-request",
            "outside-git",
            "legacy",
            "document",
            "ticket",
            "custom",
            "conversation",
            "flag",
            "other-git",
            "plan",
            "rollout",
            "log",
            "approval",
        ] {
            let mut case = sample(name);
            if name == "flag" {
                assert!(load(&case["manifest"]).is_err());
                case["manifest"].as_object_mut().unwrap().remove("share");
            }
            let kind = load(&case["manifest"]).unwrap_or_else(|why| panic!("{name}: {why}"));
            for answer in case["answers"].as_array().unwrap() {
                let ask = ToLook {
                    id: answer["id"].as_str().unwrap().into(),
                    diff: case["ask"]["artifacts"][0]["diff"].as_str().map(Into::into),
                    ..Default::default()
                };
                let mut line = answer.as_object().unwrap().clone();
                line.remove("id");
                kind.seen(&ask, line)
                    .unwrap_or_else(|why| panic!("{name}: {why}"));
            }
        }
    }

    #[test]
    fn review_targeting_has_one_item_when_reported() {
        let mut case = sample("flag");
        case["manifest"].as_object_mut().unwrap().remove("share");
        let kind = load(&case["manifest"]).unwrap();
        let body = &mut case["answers"][0]["reading"];
        for status in ["partial", "complete"] {
            body["details"]["parts"]["targeting"] = json!({"status":status,"items":[]});
            assert!(kind.reading(&ToLook::default(), body).is_err());
        }
    }

    #[test]
    fn denied_discussion_retains_only_separate_requests() {
        let mut case = sample("outside-git");
        let kind = load(&case["manifest"]).unwrap();
        let body = &mut case["answers"][0]["reading"];
        body["details"]["parts"] = json!({"discussion":{"status":"denied"}});
        body["entries"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"ask","type":"request","text":"Please review"}));
        let look = kind.reading(&ToLook::default(), body).unwrap();
        assert_eq!(look.reading.entries.len(), 1);
        assert_eq!(look.reading.entries[0].id, "ask");
        assert_eq!(look.signed.len(), 1);
        assert_eq!(look.signed[0].by_id, None);
    }

    #[test]
    fn review_keeps_account_ids_exact_even_without_a_diff() {
        for (name, exact_account, expected) in [
            ("conversation", false, "a  b"),
            ("legacy", true, "a  b"),
            ("legacy", false, "a b"),
        ] {
            let case = sample(name);
            let kind = load(&case["manifest"]).unwrap();
            let ask = ToLook {
                exact_account,
                ..Default::default()
            };
            let mut body = case["answers"][0]["reading"].clone();
            for (input, account) in [("a  b", expected), ("a b", "a b")] {
                body["actsAs"] = json!(input);
                assert_eq!(
                    kind.reading(&ask, &body).unwrap().acts_as.as_deref(),
                    Some(account)
                );
            }
        }
    }

    #[test]
    fn review_uses_the_exact_id_for_comparisons() {
        let mut case = sample("github");
        case["manifest"]["supports"]["parts"]
            .as_array_mut()
            .unwrap()
            .push(json!("diff"));
        let kind = load(&case["manifest"]).unwrap();
        let mut body = case["answers"][0]["reading"].clone();
        body["actsAs"] = json!("a  b");
        assert_eq!(
            kind.reading(&ToLook::default(), &body)
                .unwrap()
                .acts_as
                .as_deref(),
            Some("a  b")
        );
        let mut trial = body.clone();
        trial["details"]["parts"]["checks"]["items"][0]["testMerge"] = json!(true);
        assert!(kind.reading(&ToLook::default(), &trial).is_err());
        for bad in ["", " ", "a\nb"] {
            body["actsAs"] = json!(bad);
            assert!(kind.reading(&ToLook::default(), &body).is_err());
        }
    }

    #[test]
    fn review_declarations_and_answers_are_closed() {
        let case = sample("github");
        let manifest = &case["manifest"];
        for (pointer, bad) in [
            ("/supports", Json::Null),
            ("/supports/state", Json::Null),
            ("/supports/family", json!("work_item")),
            ("/supports/form", json!("incident")),
            ("/supports/state/final", json!(["other"])),
            ("/supports/state/final", json!(["closed", "closed"])),
            ("/supports/state/again", json!("state")),
            ("/supports/state/field", json!("reopens")),
            ("/supports/parts", json!(["checks", "checks"])),
            ("/supports/parts", json!([])),
            ("/supports/parts", json!(["bogus"])),
            ("/events/0/role", Json::Null),
            ("/events/0/role", json!("approve")),
            ("/events/0/when", json!({"field":"state","changes":true})),
        ] {
            let mut m = manifest.clone();
            *m.pointer_mut(pointer).unwrap() = bad;
            assert!(load(&m).is_err(), "{pointer}");
        }
        for service in ["", "a\nb", "ORCHard elsewhere", &"x".repeat(31)] {
            let mut m = manifest.clone();
            m["service"] = json!(service);
            assert!(load(&m).is_err());
        }
        let mut m = manifest.clone();
        m["supports"]["basis"] = json!("state");
        assert!(load(&m).is_err());
        let kind = load(manifest).unwrap();
        let ask = ToLook::default();
        let body = &case["answers"][0]["reading"];
        for (pointer, bad) in [
            ("/fields/reopens", json!(-1)),
            ("/fields/reopens", json!(0.5)),
            ("/entries/2/for/type", json!("actor")),
            ("/details/parts/votes/status", json!("unknown")),
            ("/details/parts/reviewers/items/0/requested", json!("true")),
            ("/details/parts/checks/items/0/result", json!("green")),
            (
                "/details/parts",
                json!({"targets":{"status":"unsupported"}}),
            ),
            ("/details/parts", json!({"checks":{"status":"complete"}})),
            (
                "/details/parts",
                json!({"votes":{"status":"complete","items":[{"vote":"approved","counts":true}]}}),
            ),
        ] {
            let mut reading = body.clone();
            *reading.pointer_mut(pointer).unwrap() = bad;
            assert!(kind.reading(&ask, &reading).is_err(), "{pointer}");
        }
        for actor in ["person", "team", "app"] {
            let mut vote = json!({"vote":"approved","voterType":actor});
            assert!(check_item("votes", &vote).is_err());
            vote["voter"] = json!("one");
            assert!(check_item("votes", &vote).is_ok());
            vote["voterType"] = json!("company");
            assert!(check_item("votes", &vote).is_err());
        }
        let batch = ["first", "second"].map(|id| ToLook {
            id: id.into(),
            ..Default::default()
        });
        let mut bad = body.clone();
        bad["details"]["parts"]["checks"] = json!({"status":"denied","items":[]});
        let answers = [bad, body.clone()]
            .into_iter()
            .zip(&batch)
            .map(|(reading, one)| {
                json!({"id": one.id, "reading": reading})
                    .as_object()
                    .unwrap()
                    .clone()
            })
            .collect();
        let result = kind.looked(&batch, answers, |_, _| {}).unwrap();
        assert!(matches!(result["first"], Seen::Unknown(..)));
        assert!(matches!(result["second"], Seen::Reading(_)));
        let mut large = body.clone();
        large["data"] = json!("x".repeat(256 * 1024));
        assert!(kind.reading(&ask, &large).is_err());
        let mut reading = body.clone();
        reading.as_object_mut().unwrap().remove("details");
        reading["fields"] = json!({"state":"unfamiliar"});
        assert!(
            kind.reading(&ask, &reading)
                .unwrap()
                .reading
                .fields
                .is_empty()
        );
        let case = sample("outside-git");
        let kind = load(&case["manifest"]).unwrap();
        let mut reading = case["answers"][0]["reading"].clone();
        assert!(kind.reading(&ask, &reading).is_err());
        let mut ask = ToLook {
            diff: Some("other".into()),
            ..ask
        };
        assert!(kind.reading(&ask, &reading).is_err());
        ask.diff = Some("v2".into());
        let mut compared = case["manifest"].clone();
        compared["fields"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"base", "type":"text", "title":"Compared with"}));
        compared["supports"]["basis"] = json!("base");
        let declared = load(&compared).unwrap();
        for wrong in [json!(" "), json!("v2\n"), json!("x".repeat(SAYS + 1))] {
            let mut different = reading.clone();
            different["fields"]["base"] = wrong;
            assert!(declared.reading(&ask, &different).is_err());
        }
        let mut no_role = reading.clone();
        no_role["entries"][0]["for"] = json!({"type":"person","id":"reader"});
        assert!(kind.reading(&ask, &no_role).is_err());
        reading["details"]["parts"]["targets"]["items"][1]["id"] = json!("env4/menu");
        assert!(kind.reading(&ask, &reading).is_err());
        reading["details"]["parts"]["targets"] = json!({"status":"unknown"});
        reading["entries"] = json!([]);
        assert!(kind.reading(&ask, &reading).is_err());
    }
}
