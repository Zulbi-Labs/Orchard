//! Checks a tool call against its contract, so `contracts` stays the only description of what a
//! worker may send. It knows the few JSON Schema keywords those contracts use and refuses a
//! schema with any other, instead of quietly not checking it.

use serde_json::{Map, Value};

type Checked = Result<(), String>;

pub fn check(schema: &Value, value: &Value) -> Checked {
    Checker { root: schema }.check(schema, value, "")
}

struct Checker<'a> {
    root: &'a Value,
}

impl Checker<'_> {
    fn check(&self, schema: &Value, value: &Value, at: &str) -> Checked {
        let Some(rules) = schema.as_object() else {
            return Err(format!("{}: the contract is broken", place(at)));
        };
        // The type first, because the other rules read a value of a wrong type as an empty one.
        // Then the length of a list, because comparing the entries of a huge one takes long.
        let first = ["type", "maxItems", "required"];
        let ordered = first.iter().filter_map(|name| rules.get_key_value(*name));
        let others = rules
            .iter()
            .filter(|(name, _)| !first.contains(&name.as_str()));
        ordered
            .chain(others)
            .try_for_each(|(keyword, rule)| self.apply(rules, keyword, rule, value, at))
    }

    fn apply(
        &self,
        rules: &Map<String, Value>,
        keyword: &str,
        rule: &Value,
        value: &Value,
        at: &str,
    ) -> Checked {
        let fail = |why: String| Err(format!("{} {why}", place(at)));
        let limit = || rule.as_u64().unwrap_or(0) as usize;
        match keyword {
            "$schema" | "$defs" | "title" | "description" | "then" | "else" => Ok(()),
            "$ref" => self.check(self.resolve(rule), value, at),
            "type" if is_a(rule, value) => Ok(()),
            "type" => fail(format!("must be of type {}", rule.as_str().unwrap_or("?"))),
            "enum" if list(rule).contains(value) => Ok(()),
            "enum" => fail(format!("must be one of {rule}")),
            "const" if rule == value => Ok(()),
            "const" => fail(format!("must be {rule}")),
            "maxLength" if text(value).chars().count() <= limit() => Ok(()),
            "maxLength" => fail(format!("must have at most {rule} characters")),
            "pattern" => match matches(rule.as_str().unwrap_or_default(), text(value)) {
                Some(true) => Ok(()),
                Some(false) if rule == "\\S" => fail("must not be empty".into()),
                Some(false) => fail(format!("must match {rule}")),
                None => fail(format!("has a pattern Orchard cannot check: {rule}")),
            },
            "minimum" if value.as_i64() >= rule.as_i64() => Ok(()),
            "minimum" => fail(format!("must be at least {rule}")),
            "maximum" if value.as_i64() <= rule.as_i64() => Ok(()),
            "maximum" => fail(format!("must be at most {rule}")),
            "minItems" if list(value).len() >= limit() => Ok(()),
            "minItems" => fail(format!("needs at least {rule} entries")),
            "maxItems" if list(value).len() <= limit() => Ok(()),
            "maxItems" => fail(format!("must have at most {rule} entries")),
            "uniqueItems" => {
                let list = list(value);
                match (1..list.len()).find(|&i| list[..i].contains(&list[i])) {
                    Some(i) => fail(format!("has the same entry twice, at {i}")),
                    None => Ok(()),
                }
            }
            "items" => list(value)
                .iter()
                .enumerate()
                .try_for_each(|(i, item)| self.check(rule, item, &format!("{at}[{i}]"))),
            "required" => {
                let missing = list(rule)
                    .iter()
                    .map(text)
                    .filter(|name| value.get(*name).is_none());
                let names: Vec<_> = missing
                    .map(|name| {
                        if let Some(fields) = rules.get("properties")
                            && fields[name]["type"] == "array"
                            && fields[name].get("minItems").is_none()
                        {
                            format!(r#"`{name}` (send `"{name}": []` for none)"#)
                        } else {
                            format!("`{name}`")
                        }
                    })
                    .collect();
                if names.is_empty() {
                    Ok(())
                } else {
                    fail(format!("needs {}", names.join(", ")))
                }
            }
            "properties" => fields(value).try_for_each(|(name, field)| match rule.get(name) {
                Some(rule) => self.check(rule, field, &inside(at, name)),
                None => Ok(()),
            }),
            "additionalProperties" => fields(value).try_for_each(|(name, _)| {
                match rules.get("properties").and_then(|known| known.get(name)) {
                    Some(_) => Ok(()),
                    None => fail(format!("has no field `{name}`")),
                }
            }),
            "dependentRequired" => fields(value).try_for_each(|(name, _)| match rule.get(name) {
                Some(needed) => self.apply(rules, "required", needed, value, at),
                None => Ok(()),
            }),
            "allOf" => list(rule)
                .iter()
                .try_for_each(|schema| self.check(schema, value, at)),
            "oneOf" => {
                let fitting = list(rule).iter();
                let fitting = fitting.filter(|schema| self.check(schema, value, at).is_ok());
                match fitting.count() {
                    1 => Ok(()),
                    _ => match rules.get("description").and_then(Value::as_str) {
                        Some(hint) => fail(format!("is invalid. {hint}")),
                        None => fail(format!("must fit exactly one of {rule}")),
                    },
                }
            }
            "not" if self.check(rule, value, at).is_err() => Ok(()),
            "not" => match rule.get("description").and_then(Value::as_str) {
                Some(hint) => fail(format!("is invalid. {hint}")),
                None => fail(format!("must not fit {rule}")),
            },
            "if" => {
                let branch = match self.check(rule, value, at) {
                    Ok(()) => "then",
                    Err(_) => "else",
                };
                match rules.get(branch) {
                    Some(schema) => self.check(schema, value, at),
                    None => Ok(()),
                }
            }
            _ => fail(format!("has a rule Orchard cannot check: {keyword}")),
        }
    }

    fn resolve(&self, reference: &Value) -> &Value {
        let pointer = text(reference).strip_prefix('#');
        let found = pointer.and_then(|pointer| self.root.pointer(pointer));
        found.unwrap_or(&Value::Null)
    }
}

fn place(at: &str) -> String {
    if at.is_empty() {
        "This call".into()
    } else {
        format!("`{at}`")
    }
}

fn inside(at: &str, name: &str) -> String {
    if at.is_empty() {
        name.into()
    } else {
        format!("{at}.{name}")
    }
}

/// JSON Schema counts 1.0 as a whole number, and the types behind the tools do not.
pub fn whole_numbers(value: Value) -> Value {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    match value {
        Value::Number(number) => match number.as_f64() {
            Some(n) if number.is_f64() && n.fract() == 0.0 && n.abs() <= EXACT => (n as i64).into(),
            _ => Value::Number(number),
        },
        Value::Array(list) => list.into_iter().map(whole_numbers).collect(),
        Value::Object(fields) => {
            let fields = fields.into_iter();
            fields
                .map(|(name, field)| (name, whole_numbers(field)))
                .collect()
        }
        other => other,
    }
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn fields(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

fn is_a(kind: &Value, value: &Value) -> bool {
    match text(kind) {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64(),
        _ => false,
    }
}

/// The patterns the contracts use. `None` for any other.
fn matches(pattern: &str, text: &str) -> Option<bool> {
    match pattern {
        "\\S" => Some(!text.trim().is_empty()),
        "^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$" | "^[A-Za-z0-9][A-Za-z0-9._/-]{0,127}$" => {
            let slash = pattern.contains('/');
            let allowed =
                |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b) || (slash && b == b'/');
            let starts = text.starts_with(|c: char| c.is_ascii_alphanumeric());
            Some(starts && text.len() <= 128 && text.bytes().all(allowed))
        }
        _ => None,
    }
}

/// What only [`check`] reads. The Claude API refuses it at the top of a tool's schema, and other
/// providers do anywhere.
const CONDITIONS: [&str; 7] = [
    "allOf",
    "dependentRequired",
    "oneOf",
    "not",
    "if",
    "then",
    "else",
];

/// The contract as a model provider accepts it: no references, every value with a type and no
/// conditions. The tool's description names those in words, and [`check`] still applies all of them.
pub fn for_a_model(schema: &Value) -> Value {
    let mut simple = without_references(schema, schema);
    if let Some(rules) = simple.as_object_mut() {
        for keyword in ["$schema", "$defs", "title"] {
            rules.remove(keyword);
        }
    }
    simple
}

fn without_references(root: &Value, schema: &Value) -> Value {
    match schema {
        Value::Object(rules) => {
            if let Some(reference) = rules.get("$ref") {
                let mut found = without_references(root, Checker { root }.resolve(reference));
                for (keyword, rule) in rules.iter().filter(|(keyword, _)| *keyword != "$ref") {
                    found[keyword] = rule.clone();
                }
                return found;
            }
            let mut simple: Map<_, _> = rules
                .iter()
                .filter(|(keyword, _)| !CONDITIONS.contains(&keyword.as_str()))
                .map(|(keyword, rule)| (keyword.clone(), without_references(root, rule)))
                .collect();
            let words = rules.get("enum").is_some_and(Value::is_array);
            if words || rules.get("const").is_some_and(Value::is_string) {
                simple.insert("type".into(), "string".into());
            }
            Value::Object(simple)
        }
        Value::Array(list) => list.iter().map(|v| without_references(root, v)).collect(),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn contract(name: &str) -> Value {
        let path = format!("{}/../../contracts/{name}", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// Returns why the example is refused after setting or removing fields.
    fn refusal(contract: &Value, example: &Value, change: Value) -> String {
        let mut example = example.clone();
        for (name, value) in change.as_object().unwrap() {
            if value.is_null() {
                example.as_object_mut().unwrap().remove(name);
            } else {
                example[name] = value.clone();
            }
        }
        check(contract, &example).expect_err(&format!("{change} was let through"))
    }

    // The same cases as in `scripts/check-contracts.py`, which uses a complete validator.
    #[test]
    fn it_agrees_with_the_full_validator_about_requests_for_help() {
        let help = contract("request-help/input.schema.json");
        let decision = contract("request-help/decision.json");
        let failure = contract("request-help/failure.json");
        assert_eq!(check(&help, &decision), Ok(()));
        assert_eq!(check(&help, &failure), Ok(()));
        let options = decision["options"].as_array().unwrap();
        for change in [
            json!({"designRef": {"revision": "r7"}}),
            json!({"designRef": {"artifactRef": "https://example.org", "revision": "r7"}}),
            json!({"textFormat": "html"}),
            json!({"presentation": {"format": "a2ui", "artifactRef": "a", "action": "approve"}}),
            json!({"approved": true}),
            json!({"recipient": "self"}),
            json!({"subjectRevision": null}),
            json!({"recommendation": null}),
            json!({"safeDefault": null}),
            json!({"options": null}),
            json!({"options": [options[0]]}),
            json!({"options": [options[0], options[0]]}),
            json!({"goal": "  "}),
            json!({"goal": "x".repeat(1201)}),
            json!({"blocking": "yes"}),
        ] {
            refusal(&help, &decision, change);
        }
        let mut more = decision.clone();
        for first_only in ["textFormat", "presentation"] {
            more.as_object_mut().unwrap().remove(first_only);
        }
        let with = |more: Value| json!({ "moreQuestions": [more] });
        let mut all = failure.clone();
        all["moreQuestions"] = json!([more, failure]);
        assert_eq!(check(&help, &all), Ok(()));
        refusal(&help, &decision, with(decision.clone()));
        refusal(&help, &decision, with(all));
        for missing in ["subjectRevision", "recommendation", "options", "goal"] {
            let mut more = more.clone();
            more.as_object_mut().unwrap().remove(missing);
            let why = refusal(&help, &decision, with(more));
            assert!(
                why.contains("moreQuestions[0]") && why.contains(missing),
                "{why}"
            );
        }
        let design = &decision["designRef"];
        assert!(refusal(&help, &failure, json!({"designRef": design})).contains("subjectRevision"));
        let empty = check(&help, &json!({})).unwrap_err();
        assert!(
            empty.contains("`kind`") && !empty.contains("`options`"),
            "{empty}"
        );
        let missing = json!({"kind": "decision"});
        let why = refusal(&help, &failure, missing);
        for field in ["options", "recommendation", "subjectRevision"] {
            assert!(why.contains(field), "{why}");
        }
        let permission = json!({"kind": "permission", "subjectRevision": "v3"});
        assert!(refusal(&help, &failure, permission).contains("requestedScope"));
    }

    #[test]
    fn it_agrees_with_the_full_validator_about_feedback() {
        let feedback = contract("submit-feedback/input.schema.json");
        let example = contract("submit-feedback/example.json");
        assert_eq!(check(&feedback, &example), Ok(()));
        for change in [
            json!({"impact": " "}),
            json!({"evidenceRefs": ["a", "a"]}),
            json!({"actor": "owner"}),
            json!({"priority": "urgent"}),
            json!({"publish": true}),
        ] {
            refusal(&feedback, &example, change);
        }
    }

    fn sized(kind: &str, size: i64) -> Value {
        let each = 0..size;
        match kind {
            "text" => "\u{1f333}".repeat(size as usize).into(),
            "ref" => "r".repeat(size as usize).into(),
            "texts" => each.map(|n| format!("t {n}")).collect(),
            "refs" => each.map(|n| format!("r{n}")).collect(),
            "options" => each
                .map(|n| json!({"label": n.to_string(), "consequence": "c"}))
                .collect(),
            "findings" => each
                .map(|n| json!({"weight": "small", "text": n.to_string(), "evidence": "e"}))
                .collect(),
            "answered" => each
                .map(|n| json!({"review": "r", "finding": 1, "became": "repaired", "why": n.to_string()}))
                .collect(),
            "questions" => each
                .map(|n| {
                    json!({"kind": "clarification", "goal": "g", "situation": "s",
                        "ask": n.to_string(), "blocking": true, "safeDefault": "d"})
                })
                .collect(),
            "number" => size.into(),
            other => panic!("{other}"),
        }
    }

    /// `scripts/check-contracts.py` reads the same list with a complete validator.
    #[test]
    fn it_agrees_with_the_full_validator_about_limits() {
        let shared = contract("worker-tools/limits.json");
        for limit in list(&shared["limits"]) {
            let name = text(&limit["schema"]);
            let schema = contract(name);
            let most = limit["most"].as_i64().unwrap();
            let mut sizes = vec![(most, true), (most + 1, false)];
            if let Some(least) = limit["least"].as_i64() {
                sizes.extend([(least, true), (least - 1, false)]);
            }
            for (size, valid) in sizes {
                let mut call = shared["examples"][name].clone();
                let field = format!("/{}", text(&limit["field"]).replace('.', "/"));
                let (place, last) = field.rsplit_once('/').unwrap();
                let value = sized(text(&limit["kind"]), size);
                call.pointer_mut(place).unwrap()[last] = value;
                let checked = check(&schema, &call);
                assert_eq!(checked.is_ok(), valid, "{limit} {size}: {checked:?}");
            }
        }
    }

    #[test]
    fn it_agrees_with_the_full_validator_about_a_list_of_tasks() {
        let tasks = contract("proposal/tasks.schema.json");
        let example = contract("proposal/example.json");
        assert_eq!(check(&tasks, &example), Ok(()));
        for case in list(&contract("proposal/refused.json")) {
            refusal(&tasks, &example, case["change"].clone());
        }
        let one = |field: &str, value: Value| {
            let mut line = example["tasks"][0].clone();
            line[field] = value;
            check(&tasks, &json!({ "why": "w", "tasks": [line] }))
        };
        let wait = |wait: Value| one("waits", json!([wait]));
        let named = json!({"on": "t1", "step": "phase", "phase": "Review", "why": "w"});
        let why = wait(json!({"why": "No target"})).unwrap_err();
        assert!(
            why.contains("tasks[0].waits[0]") && why.contains("exactly one of `on`, `onNew`"),
            "{why}"
        );
        for fits in [
            one(
                "askMe",
                json!([{"step":"Implement","actions":["answer","merge"]}]),
            ),
            one("flag", "team/new-export".into()),
            wait(json!({"on": "t1", "why": "w"})),
            wait(json!({"onNew": "button", "step": "merging", "why": "w"})),
            wait(named),
            one("priority", "urgent".into()),
        ] {
            assert_eq!(fits, Ok(()));
        }
        for refused in [
            one("askMe", json!([{"step":"Implement","actions":["publish"]}])),
            one(
                "askMe",
                json!([{"step":"Implement","actions":["merge","merge"]}]),
            ),
            one(
                "askMe",
                json!([{"step":"Review","actions":["start"],"review":false}]),
            ),
            one("flag", Value::Null),
            one("flag", "new export".into()),
            one("priority", "asap".into()),
            one("priority", 1.into()),
            wait(json!({"why": "For nothing"})),
            wait(json!({"on": "t1", "onNew": "button", "why": "For two"})),
            wait(json!({"on": "t1", "step": "phase", "why": "w"})),
            wait(json!({"on": "t1", "step": "merging", "phase": "Review", "why": "w"})),
            wait(json!({"on": "t1", "phase": "Review", "why": "w"})),
        ] {
            assert!(refused.is_err());
        }
    }

    #[test]
    fn twenty_tasks_can_suggest_twelve_agents_each_with_long_step_names() {
        let schema = contract("proposal/tasks.schema.json");
        let names: Vec<_> = (0..20)
            .map(|i| format!("{}{i:02}", "𐌀".repeat(78)))
            .collect();
        let agents: Vec<_> = names
            .iter()
            .take(12)
            .map(|step| {
                json!({
                    "step": step, "account": "a".repeat(128), "model": "m".repeat(128)
                })
            })
            .collect();
        let tasks: Vec<_> = (0..20)
            .map(|i| {
                json!({
                    "key": format!("task-{i}"), "title": names[i], "outcome": "A change.",
                    "workflow": "engineering/long", "waits": [],
                    "design": { "text": "a".repeat(20_000), "accept": true },
                    "starts": { "account": "b".repeat(128), "phases": names, "agents": agents }
                })
            })
            .collect();
        let mut call = json!({"why": "Work", "tasks": tasks});
        assert_eq!(check(&schema, &call), Ok(()));
        let size = serde_json::to_vec(&call).unwrap().len() + 4096;
        assert!(size + 64 * 1024 < crate::bridge::LONGEST_MESSAGE, "{size}");
        let extra = json!({ "step": names[12], "account": "a", "model": "m" });
        call["tasks"][0]["starts"]["agents"]
            .as_array_mut()
            .unwrap()
            .push(extra);
        assert!(check(&schema, &call).unwrap_err().contains("at most 12"));
    }

    /// The largest value that `schema` in the contract `root` allows, with `sign` bytes for each character.
    fn largest(root: &Value, schema: &Value, sign: usize) -> usize {
        if let Some(reference) = schema.get("$ref") {
            // What stands beside it can be a smaller limit.
            let mut found = Checker { root }.resolve(reference).clone();
            for (keyword, rule) in fields(schema).filter(|(keyword, _)| *keyword != "$ref") {
                found[keyword] = rule.clone();
            }
            return largest(root, &found, sign);
        }
        let limit = |keyword: &str| schema[keyword].as_u64().map(|limit| limit as usize);
        match schema["type"].as_str() {
            Some("object") => {
                // Of `"oneOf": [{ "required": ["text"] }, { "required": ["draft"] }]` only one is ever there.
                let ways = schema["oneOf"].as_array().into_iter().flatten();
                let mut either: Vec<_> = (ways.filter(|way| fields(way).count() == 1))
                    .filter_map(|way| way["required"].as_array()?[..].first()?.as_str())
                    .collect();
                // Of the lists that `not` keeps apart only one ever has an entry.
                let apart = &schema["not"];
                assert!(
                    either.is_empty() || apart.is_null(),
                    "only one of both is counted"
                );
                let lists = list(&apart["required"]).iter().filter_map(Value::as_str);
                either.extend(lists.filter(|name| apart["properties"][name]["minItems"] == 1));
                let size =
                    |(name, field): (&String, &Value)| name.len() + 4 + largest(root, field, sign);
                let is_one = |name: &String| either.contains(&name.as_str());
                let (one, all): (Vec<_>, Vec<_>) =
                    fields(&schema["properties"]).partition(|(name, _)| is_one(name));
                let one = one.into_iter().map(size).max().unwrap_or(0);
                one + all.into_iter().map(size).sum::<usize>()
            }
            Some("array") => {
                let entries = limit("maxItems").expect("every list has a limit");
                assert!(entries <= 200, "comparing the entries takes long");
                entries * (1 + largest(root, &schema["items"], sign))
            }
            _ if schema["enum"].is_array() || schema["const"].is_string() => 32,
            Some("string") if schema["pattern"] == "\\S" => 2 + sign * limit("maxLength").unwrap(),
            Some("string") => 2 + 128,
            Some("integer") => limit("maximum").unwrap().to_string().len(),
            Some("boolean") => 5,
            other => panic!("{other:?}"),
        }
    }

    /// Nothing the Host refuses for its size alone would pass the published contract, with every
    /// character as long as JSON can make it. Only a list of twenty long designs has to be in
    /// plain letters for that. A full list of findings beside full gaps, and five full questions, have
    /// to be in any script that is not escaped.
    #[test]
    fn the_largest_call_a_contract_allows_gets_through() {
        for tool in crate::Tool::ALL {
            let around = 4096; // The rest of the message: its ID, `_meta` and the tool's name.
            let sign = match tool {
                crate::Tool::ProposeTasks => 1,
                crate::Tool::FinishPhase | crate::Tool::RequestHelp => 4,
                _ => 12,
            };
            let contract = tool.contract();
            let largest = around + largest(&contract, &contract, sign);
            assert!(
                largest < crate::bridge::LONGEST_MESSAGE,
                "{}: {largest}",
                tool.name()
            );
            assert!(largest < crate::Limits::default().body_bytes);
        }
    }

    #[test]
    fn what_a_review_found_and_what_became_of_it_never_come_together() {
        let finish = contract("worker-tools/finish_phase.schema.json");
        let found = json!([{"weight": "small", "text": "Late.", "evidence": "Read."}]);
        let became =
            json!([{"review": "r-1", "finding": 1, "became": "repaired", "why": "In a.rs."}]);
        let with = |findings: &Value, answered: &Value| {
            let call =
                json!({"summary": "s", "gaps": [], "findings": findings, "answered": answered});
            check(&finish, &call)
        };
        let why = with(&found, &became).unwrap_err();
        assert!(why.contains("either `findings` or `answered`"), "{why}");
        // Models often send an empty list for none.
        let none = json!([]);
        for (findings, answered) in [(&found, &none), (&none, &became), (&none, &none)] {
            assert_eq!(with(findings, answered), Ok(()));
        }
    }

    #[test]
    fn a_huge_list_is_refused_before_it_is_compared() {
        let help = contract("request-help/input.schema.json");
        let failure = contract("request-help/failure.json");
        let refs: Vec<_> = (0..200_000).map(|n| format!("r{n}")).collect();
        let why = refusal(&help, &failure, json!({"evidenceRefs": refs}));
        assert!(why.contains("at most 200"), "{why}");
    }

    #[test]
    fn a_whole_number_may_have_a_point() {
        let pass = contract("worker-tools/pass_up.schema.json");
        for (version, valid) in [
            ("1.0", true),
            ("1.5", false),
            ("1e30", false),
            ("-1", false),
        ] {
            let call = format!("{{\"requestId\":\"q\",\"version\":{version}}}");
            let call = whole_numbers(serde_json::from_str(&call).unwrap());
            assert_eq!(check(&pass, &call).is_ok(), valid, "{version}");
        }
    }

    #[test]
    fn a_rule_it_does_not_know_refuses_everything() {
        for schema in [
            json!({"anyOf": []}),
            json!({"pattern": "^x$"}),
            json!({"$ref": "https://example.org/schema"}),
            json!({"type": "number"}),
        ] {
            assert!(check(&schema, &json!("x")).is_err(), "{schema}");
        }
    }
}
