//! Return to a design after leaving its first, finished change out for one approval.
use crate::program::*;
use serde_json::{Value, json};
use std::{
    thread::sleep,
    time::{Duration, Instant},
};

pub fn yes(page: &Value) -> Value {
    let mut body = approval(page);
    body["changes"] = read_changes(page);
    if let Some(shown) = page["behind"].get("shown") {
        body["behind"] = shown.clone();
    }
    body
}

pub fn leave_data_out(host: &Orchard, task: &str, before_last: impl Fn()) {
    finish_data(host, task, before_last);
    leave_out(host, task);
}

pub fn finish_data(host: &Orchard, task: &str, before_last: impl Fn()) {
    let path = format!("/api/tasks/{task}/approve");
    host.tap(&path, &yes(&host.task(task)));
    let data = || of(&host.task(task), 0);
    for name in ["Implement", "Verify", "Review"] {
        let (to, body) = start(&data(), name);
        host.tap(&to, &body);
        let began = Instant::now();
        loop {
            let page = data();
            let step = phase(&page, name);
            if step["status"] == "result"
                && step.get("handoffBlocked").is_none()
                && checks_ended(step)
            {
                break;
            }
            assert!(began.elapsed() < Duration::from_secs(30), "{step}");
            sleep(Duration::from_millis(50));
        }
        if name == "Review" {
            before_last();
        }
        let (to, mut body) = decide(&data(), name, "accept");
        body["despiteChecks"] = true.into();
        host.tap(&to, &body);
    }
}

pub fn leave_out(host: &Orchard, task: &str) {
    let path = format!("/api/tasks/{task}/approve");
    let page_only = TWO_CHANGES
        .replace(
            "```change\nname: data\ntitle: Quiet hours in the data\nstands on: nothing\n```\n\n",
            "",
        )
        .replace("stands on: data", "stands on: nothing");
    let page = host.tap(
        &format!("/api/tasks/{task}/design"),
        &json!({"after":1,"text":page_only}),
    );
    let out = host.tap(&path, &yes(&page));
    assert_eq!(out["changes"][1]["out"], true);
}

pub fn back(host: &Orchard, task: &str, design: &str) -> Value {
    let page = host.tap(
        &format!("/api/tasks/{task}/design"),
        &json!({"after":2,"text":design}),
    );
    let plan = host.get(&format!("/api/tasks/{task}/approval-plan"));
    assert_eq!(
        plan["returning"],
        json!([page["changes"][1]["id"]]),
        "{plan}"
    );
    page
}

pub fn plan(host: &Orchard, task: &str, page: &Value) -> Vec<Value> {
    plan_for(host, task, &yes(page))
}

pub fn plan_for(host: &Orchard, task: &str, body: &Value) -> Vec<Value> {
    let plan = approval_preview(host, task, body);
    plan["effects"]
        .as_array()
        .unwrap_or_else(|| panic!("{plan}"))
        .clone()
}

/// The browser plays the same rows. Each one must reach the Host intact.
pub fn checked(host: &Orchard, task: &str, page: &Value, case: &str) -> Value {
    let cases: Value = serde_json::from_str(include_str!("../web/tests/merge-cases.json")).unwrap();
    let row = &cases["returning"][case];
    let after = &page["changes"][1]["afterApproval"];
    let list = after["accept"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{case}: {list:?}");
    let fact = &list[0]["fact"];
    let sent = plan(host, task, page);
    assert_eq!(sent.len(), 1, "{case}: {sent:?}");
    assert_eq!(sent[0]["fact"], *fact, "{case}");
    assert!(
        text(&sent[0]["says"]).contains(text(&row["says"])),
        "{case}"
    );
    assert_eq!(fact["kind"], row["kind"], "{case}: {list:?}");
    assert!(
        text(&list[0]["says"]).contains(text(&row["says"])),
        "{case}: {list:?}"
    );
    assert_eq!(fact["later"], row["later"] == true);
    assert_eq!(fact["then"][0]["action"], row["then"]);
    let data = page["namesChanges"]["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == page["changes"][1]["id"])
        .unwrap();
    assert_eq!(data["merged"], row["merged"]);
    let path = format!("/api/tasks/{task}/approve");
    let mut body = yes(page);
    assert_eq!(host.refused(&path, &body).0, 409);
    body["effects"] = json!([fact]);
    body["effects"][0]["target"] = "another".into();
    assert_eq!(host.refused(&path, &body).0, 409);
    body["effects"] = json!([fact]);
    body
}
