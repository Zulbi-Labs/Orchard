//! The example of `contracts/artifact` as a folder that a stranger wrote, with files that it is about.
//! Each program that Orchard starts leaves a line, so a case knows what ran.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::program::*;

pub const KIND: &str = "/api/kinds/example%2Fswitch-file";

pub struct Outside {
    pub place: Place,
}

impl Outside {
    pub fn new() -> Self {
        Self::at(Place::new())
    }

    pub fn at(place: Place) -> Self {
        let there = Self { place };
        let example = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../contracts/artifact/example"
        );
        fs::create_dir_all(there.kind("")).unwrap();
        for folder in [
            there.place.data(),
            there.place.data().join("artifact-types"),
        ] {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
        for file in ["artifact-type.json", "main.mjs"] {
            fs::copy(format!("{example}/{file}"), there.kind(file)).unwrap();
        }
        let asked = json!(there.place.path("asked.txt")).to_string();
        there.rewrite("main.mjs", |text| {
            text.replace(
                "const asked = JSON.parse(readFileSync(0, \"utf8\"));",
                &format!(
                    "const asked = JSON.parse(readFileSync(0, \"utf8\"));\n\
                     const ASKED = {asked};\n\
                     writeFileSync(ASKED, asked.question + \" \" + Object.keys(process.env).sort() + \"\\n\", {{ flag: \"a\" }});"
                ),
            )
        });
        there.switch("new-menu", 10, "running");
        there
    }

    pub fn kind(&self, file: &str) -> PathBuf {
        self.place
            .data()
            .join("artifact-types/switch-file")
            .join(file)
    }

    pub fn rewrite(&self, file: &str, change: impl FnOnce(String) -> String) {
        let before = fs::read_to_string(self.kind(file)).unwrap();
        let after = change(before.clone());
        assert_ne!(before, after, "nothing changed in {file}");
        fs::write(self.kind(file), after).unwrap();
    }

    pub fn file(&self, name: &str) -> PathBuf {
        let folder = self.place.path("").canonicalize().unwrap();
        folder.join(format!("{name}.switch.json"))
    }

    pub fn switch(&self, name: &str, percent: u32, owner: &str) {
        let switch = json!({"title": name, "on": true, "percent": percent, "owner": owner});
        fs::write(self.file(name), switch.to_string()).unwrap();
    }

    pub fn change(&self, name: &str, change: impl FnOnce(&mut Value)) {
        let mut switch = self.says(name);
        change(&mut switch);
        fs::write(self.file(name), switch.to_string()).unwrap();
    }

    pub fn says(&self, name: &str) -> Value {
        serde_json::from_slice(&fs::read(self.file(name)).unwrap()).unwrap()
    }

    /// Which questions its program got.
    pub fn asked(&self) -> Vec<String> {
        let all = fs::read_to_string(self.place.path("asked.txt")).unwrap_or_default();
        let first = |line: &str| line.split(' ').next().unwrap().to_owned();
        all.lines().map(first).collect()
    }
}

pub fn shown(host: &Orchard) -> Value {
    let kinds = host.get("/api/kinds");
    let mut all = kinds["attached"].as_array().unwrap().iter();
    let one = all.find(|kind| kind["id"] == "example/switch-file");
    one.unwrap_or_else(|| panic!("{}", kinds["refused"]))
        .clone()
}

pub fn agree(host: &Orchard) {
    let shown = shown(host)["shown"].clone();
    host.tap(&format!("{KIND}/agree"), &json!({ "shown": shown }));
}

pub fn allow_changes(host: &Orchard, artifact: &Value, task: &str) -> Value {
    let shown = host.get(&at(artifact, ""));
    let link = shown["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["taskId"] == task)
        .unwrap();
    assert_eq!(link["access"]["change"], false, "{link}");
    let path = format!("/api/links/{}/access", text(&link["id"]));
    host.tap(&path, &json!({"number":link["number"],"shown":link["access"]["shown"],"action":"change","allow":true}))
}

pub fn link_with_changes(host: &Orchard, outside: &Outside, name: &str, task: &str) -> Value {
    let artifact = link(host, outside, name, task);
    allow_changes(host, &artifact, task)
}

pub fn link(host: &Orchard, outside: &Outside, name: &str, task: &str) -> Value {
    let mut new = to_link(outside, name, task);
    new["byItself"] = would_act(host, outside, name, task);
    host.tap("/api/artifacts", &new)
}

/// What the page says before that tap: what rules of the owner let happen by itself at it then.
pub fn would_act(host: &Orchard, outside: &Outside, name: &str, task: &str) -> Value {
    let theirs = outside.file(name);
    let theirs = theirs.display();
    let of = format!("task={task}&kind=example%2Fswitch-file&theirs={theirs}");
    host.get(&format!("/api/artifacts/would?{of}"))["byItself"].take()
}

pub fn to_link(outside: &Outside, name: &str, task: &str) -> Value {
    json!({"kindId": "example/switch-file", "theirs": outside.file(name), "taskId": task,
        "role": "The switch of the menu", "wants": []})
}

pub fn at(artifact: &Value, what: &str) -> String {
    format!("/api/artifacts/{}{what}", text(&artifact["id"]))
}

pub fn look(host: &Orchard, artifact: &Value) -> Value {
    host.tap(&at(artifact, "/look"), &json!({}))
}

pub fn to(host: &Orchard, artifact: &Value, percent: u32) -> Value {
    json!({"action": "set_percent", "input": [{"name": "percent", "value": percent}],
        "version": artifact["version"], "reading": artifact["reading"],
        "shown": shown(host)["shown"]})
}

pub fn field<'a>(artifact: &'a Value, name: &str) -> &'a Value {
    let mut fields = artifact["fields"].as_array().unwrap().iter();
    &fields.find(|field| field["name"] == name).unwrap()["value"]
}

pub fn events(artifact: &Value) -> Vec<&str> {
    let news = artifact["news"].as_array().unwrap().iter();
    news.map(|one| text(&one["event"])).collect()
}

pub fn a_task(host: &Orchard, outside: &Outside) -> String {
    let project = host.add_project(&outside.place);
    host.add_task(&project, "New menu")
}

pub fn until<T>(what: &str, is: impl Fn() -> Option<T>) -> T {
    let began = Instant::now();
    loop {
        if let Some(there) = is() {
            return there;
        }
        assert!(began.elapsed().as_secs() < 60, "never {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}
