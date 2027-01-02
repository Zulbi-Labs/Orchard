//! A small artifact type of a stranger that says what a place contains.
#![allow(dead_code)] // Each journey uses its own part of this.

use std::{fs, os::unix::fs::PermissionsExt};

use serde_json::json;

use crate::program::*;

pub const PLACE: &str = "cafe/place";

/// A place is a file that says which changes are there. It writes down what it was asked.
const PLACES: &str = r#"
import { appendFileSync, readFileSync } from "node:fs";
const say = (line) => process.stdout.write(JSON.stringify(line) + "\n");
const asked = JSON.parse(readFileSync(0, "utf8"));
if (asked.question === "find") say({ found: { id: asked.text, title: "The shop" } });
for (const { id, contains = [] } of asked.artifacts ?? []) {
  appendFileSync(`${id}.asked`, JSON.stringify(contains) + "\n");
  try {
    const { version, has } = JSON.parse(readFileSync(id, "utf8"));
    const answer = (change) => ({ version: change, is: has.includes(change) ? "yes" : "no", says: `It runs ${version}.` });
    say({ id, reading: { title: "The shop", version, fields: { open: true }, entries: [], contains: contains.map(answer) } });
  } catch {
    let wait; try { wait = Number(readFileSync(`${id}.until`, "utf8")); } catch {}
    say({ id, unknown: "Nobody answers.", ...(wait !== undefined && { notBefore: new Date(Date.now() + wait * 1000).toISOString() }) });
  }
}
say({ done: true });
"#;

pub fn add_places(place: &Place) {
    let folder = place.data().join("artifact-types/place");
    fs::create_dir_all(&folder).unwrap();
    for private in [place.data(), place.data().join("artifact-types")] {
        fs::set_permissions(private, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let says = json!({
        "format": 1, "name": PLACE, "version": "1.0.0", "title": "Place",
        "description": "A place.", "command": ["node", "./main.mjs"], "contains": true,
        "finds": [{"says": "Its file", "example": "/shop.json", "starts": ["/"]}],
        "fields": [{"name": "open", "title": "Open", "type": "yes_no"}],
        "reaches": ["Only a file."],
    });
    fs::write(folder.join("artifact-type.json"), says.to_string()).unwrap();
    fs::write(folder.join("main.mjs"), PLACES).unwrap();
}

/// The owner links the place to this task, without another look.
pub fn link_place(orchard: &Orchard, file: &str, task: &str) -> String {
    let found = orchard.get(&format!("/api/artifacts/find?text={file}"));
    let found = &found["found"][0];
    let link = json!({
        "kindId": PLACE, "theirs": found["theirs"], "taskId": task, "role": "Where it runs", "wants": [],
    });
    let artifact = orchard.tap("/api/artifacts", &link);
    format!("/api/artifacts/{}", text(&artifact["id"]))
}
