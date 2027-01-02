// Guards rights, tap, data: only the files of the last yes run, and a folder comes in once
// Runs with: artifact-types
// In Orchard: yes
//! The owner names a folder with an artifact type, agrees to it, brings in a newer one later and takes it out
//! again. Orchard runs only its own copy, and only the files of the last yes.

mod program;
#[allow(dead_code)] // Each journey uses its own part of it.
mod switch;

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::PathBuf,
};

use program::*;
use serde_json::{Value, json};
use switch::*;

const KINDS: &str = "/api/kinds";

/// The example as somebody's own folder, and nothing of it in Orchard's.
struct Mine {
    outside: Outside,
    folder: PathBuf,
}

impl Mine {
    fn new() -> Self {
        let outside = Outside::new();
        let folder = outside.place.path("my-switch");
        fs::rename(outside.kind(""), &folder).unwrap();
        Self { outside, folder }
    }

    fn rewrite(&self, file: &str, change: impl FnOnce(String) -> String) {
        let path = self.folder.join(file);
        let before = fs::read_to_string(&path).unwrap();
        fs::write(path, change(before)).unwrap();
    }

    fn version(&self, from: &str, to: &str) {
        self.rewrite("artifact-type.json", |text| text.replace(from, to));
    }

    fn named(&self) -> Value {
        json!({ "folder": self.folder })
    }

    /// Orchard's copies of it, by their folders.
    fn copies(&self) -> Vec<PathBuf> {
        let place = self.outside.place.data().join("kinds-copied");
        let kinds = fs::read_dir(place).into_iter().flatten().flatten();
        let all = kinds.flat_map(|kind| fs::read_dir(kind.path()).into_iter().flatten().flatten());
        let all = all.map(|entry| entry.path());
        all.filter(|path| path.is_dir()).collect()
    }
}

/// Other artifact types come with Orchard.
fn is_there(kinds: &Value) -> bool {
    let mut kinds = kinds["attached"].as_array().unwrap().iter();
    kinds.any(|kind| kind["id"] == "example/switch-file")
}

fn ids(uses: &Value) -> Vec<Value> {
    let uses = uses.as_array().unwrap().iter();
    uses.map(|one| one["id"].clone()).collect()
}

/// What the owner sends to take out what is on screen.
fn out(kind: &Value) -> Value {
    json!({"shown": kind["shown"], "uses": ids(&kind["uses"])})
}

#[test]
fn a_folder_comes_in_as_a_copy_and_runs_only_after_a_yes() {
    let mine = Mine::new();
    let host = Orchard::start(&mine.outside.place);
    assert!(!is_there(&host.get(KINDS)));
    let task = a_task(&host, &mine.outside);

    host.tap(KINDS, &mine.named());
    let kind = shown(&host);
    assert_eq!(kind["copiedFrom"], json!(mine.folder));
    assert_eq!(kind["agreedAt"], Value::Null);
    assert_ne!(kind["folder"], kind["copiedFrom"]);
    let link_it = to_link(&mine.outside, "new-menu", &task);
    assert_eq!(host.refused("/api/artifacts", &link_it).0, 422);
    assert_eq!(mine.outside.asked(), [""; 0], "it ran without a yes");

    agree(&host);
    // What somebody writes in the folder afterwards changes nothing here.
    mine.rewrite("main.mjs", |_| "process.exit(1)".into());
    let artifact = link(&host, &mine.outside, "new-menu", &task);
    assert_eq!(artifact["state"], "known", "{artifact}");
    assert_eq!(shown(&host)["changed"], json!([]));
    host.stop();
}

fn reimport_renamed_manifest(start_old: bool) {
    let mine = Mine::new();
    let current = mine.folder.join("artifact-type.json");
    let old = mine.folder.join("kind.json");
    if start_old {
        fs::rename(&current, &old).unwrap();
    }
    let host = Orchard::start(&mine.outside.place);
    host.tap(KINDS, &mine.named());
    agree(&host);
    let before = shown(&host);
    assert!(before["agreedAt"].is_string());
    let hint =
        json!("Rename kind.json to artifact-type.json in the original folder for the next update.");
    if start_old {
        // The previous release kept just the digest and source folder.
        let list = mine.copies()[0].parent().unwrap().join("copies.json");
        let saved = json!([{"digest": before["shown"], "from": mine.folder}]);
        fs::write(list, saved.to_string()).unwrap();
        assert_eq!(shown(&host), before);
    }
    assert_eq!(
        &before["rename"],
        if start_old { &hint } else { &Value::Null }
    );
    let (from, to) = if start_old {
        (&old, &current)
    } else {
        (&current, &old)
    };
    fs::rename(from, to).unwrap();
    assert_eq!(shown(&host), before);
    host.tap(KINDS, &mine.named());
    let check = |host: &Orchard| {
        let now = shown(host);
        assert_eq!(&now["rename"], if start_old { &Value::Null } else { &hint });
        assert_eq!(now["shown"], before["shown"]);
        assert_eq!(now["agreedAt"], before["agreedAt"]);
        assert_eq!(now["changed"], json!([]));
        assert_eq!(now["newer"], Value::Null);
    };
    check(&host);
    host.stop();
    let host = Orchard::start(&mine.outside.place);
    check(&host);

    fs::rename(to, from).unwrap();
    mine.rewrite("main.mjs", |text| text + " ");
    host.tap(KINDS, &mine.named());
    let now = shown(&host);
    assert_eq!(now["rename"], before["rename"]);
    assert_eq!(now["newer"]["rename"], Value::Null);
    assert_eq!(now["agreedAt"], before["agreedAt"]);
    assert_ne!(now["newer"]["shown"], before["shown"]);
    assert_eq!(now["newer"]["changed"], json!(["main.mjs"]));
    assert_eq!(now["newer"]["agreedAt"], Value::Null);
    host.tap(&format!("{KIND}/take-out"), &out(&now["newer"]));
    assert_eq!(shown(&host), before);
    host.stop();
}

#[test]
fn reimport_clears_the_hint_when_the_source_uses_the_new_name() {
    reimport_renamed_manifest(true);
}

#[test]
fn reimport_shows_the_hint_when_the_source_uses_the_old_name() {
    reimport_renamed_manifest(false);
}

#[test]
fn an_update_waits_beside_what_is_in_force() {
    let mine = Mine::new();
    let host = Orchard::start(&mine.outside.place);
    let task = a_task(&host, &mine.outside);
    host.tap(KINDS, &mine.named());
    agree(&host);
    let artifact = link(&host, &mine.outside, "new-menu", &task);
    let first = shown(&host);

    // The same files are no update.
    host.tap(KINDS, &mine.named());
    assert_eq!(shown(&host)["newer"], Value::Null);
    assert_eq!(shown(&host)["agreedAt"], first["agreedAt"]);

    mine.version("1.0.0", "1.1.0");
    host.tap(KINDS, &mine.named());
    let now = shown(&host);
    assert_eq!(
        (&now["version"], &now["shown"]),
        (&json!("1.0.0"), &first["shown"])
    );
    assert_eq!(now["agreedAt"], first["agreedAt"]);
    let newer = &now["newer"];
    assert_eq!(newer["version"], "1.1.0", "{newer}");
    assert_eq!(newer["changed"], json!(["artifact-type.json"]));
    assert_eq!(newer["agreedAt"], Value::Null);
    let done = host.tap(&at(&artifact, "/act"), &to(&host, &artifact, 20));
    assert_eq!(done["state"], "did", "the old one stands still: {done}");

    // Another update takes the place of the one that waits. A yes to that one is none to this.
    let passed = json!({ "shown": newer["shown"] });
    mine.version("1.1.0", "1.2.0");
    host.tap(KINDS, &mine.named());
    assert_eq!(host.refused(&format!("{KIND}/agree"), &passed).0, 409);
    until("the old copy is deleted", || {
        (mine.copies().len() == 2).then_some(())
    });

    // The owner keeps what they have.
    let newer = shown(&host)["newer"].clone();
    host.tap(&format!("{KIND}/take-out"), &out(&newer));
    assert_eq!(shown(&host)["newer"], Value::Null);
    assert_eq!(shown(&host)["agreedAt"], first["agreedAt"]);

    // Another folder with the same name is an update too, and Orchard remembers it over a start.
    let moved = mine.outside.place.path("moved");
    fs::rename(&mine.folder, &moved).unwrap();
    host.tap(KINDS, &json!({ "folder": moved }));
    host.stop();
    let host = Orchard::start(&mine.outside.place);
    let newer = shown(&host)["newer"].clone();
    assert_eq!(
        (&newer["version"], &newer["copiedFrom"]),
        (&json!("1.2.0"), &json!(moved))
    );
    host.tap(
        &format!("{KIND}/agree"),
        &json!({ "shown": newer["shown"] }),
    );
    let now = shown(&host);
    assert_eq!(
        (&now["version"], &now["newer"]),
        (&json!("1.2.0"), &Value::Null)
    );
    assert!(now["agreedAt"].is_string(), "{now}");
    let artifact = look(&host, &artifact);
    assert_eq!(artifact["state"], "known", "{artifact}");
    host.stop();
}

#[test]
fn a_kind_goes_out_again_with_what_uses_it_on_screen() {
    let mine = Mine::new();
    let host = Orchard::start(&mine.outside.place);
    let project = host.add_project(&mine.outside.place);
    let task = host.add_task(&project, "New menu");
    host.tap(KINDS, &mine.named());
    agree(&host);
    let before = out(&shown(&host));
    let artifact = link(&host, &mine.outside, "new-menu", &task);
    let rule = json!({"kindId": "example/switch-file", "action": "set_percent", "who": "worker",
        "conditions": [], "input": [], "shown": shown(&host)["shown"], "number": 0});
    host.tap(&format!("/api/projects/{project}/rules"), &rule);

    let kind = shown(&host);
    let uses = kind["uses"].as_array().unwrap();
    assert_eq!(uses.len(), 2, "{uses:?}");
    assert_eq!(uses[0]["says"], "new-menu");
    assert_eq!(uses[0]["artifactId"], artifact["id"]);
    assert!(
        text(&uses[1]["says"]).starts_with("The worker of a linked task may"),
        "{uses:?}"
    );
    let path = format!("{KIND}/take-out");
    assert_eq!(
        host.refused(&path, &before).0,
        409,
        "it uses more than that"
    );

    let mut yes = out(&kind);
    yes["requestId"] = new_id().into();
    let left = host.tap(&path, &yes);
    assert!(!is_there(&left));
    assert_eq!(left["missing"], json!(["example/switch-file"]));
    assert!(!is_there(&host.tap(&path, &yes)), "twice is once");
    until("its copy is deleted", || {
        mine.copies().is_empty().then_some(())
    });
    assert!(
        mine.folder.join("artifact-type.json").exists(),
        "the folder is the owner's"
    );
    let ran = mine.outside.asked().len();
    assert!(host.refused(&at(&artifact, "/look"), &json!({})).0 >= 400);
    assert_eq!(host.get(&at(&artifact, ""))["title"], "new-menu");

    // Coming back is no yes.
    host.tap(KINDS, &mine.named());
    assert_eq!(shown(&host)["agreedAt"], Value::Null);
    assert_eq!(host.refused(&at(&artifact, "/look"), &json!({})).0, 422);
    assert_eq!(mine.outside.asked().len(), ran);
    host.stop();
}

#[test]
fn what_is_no_kind_or_not_orchards_to_replace_is_refused() {
    let mine = Mine::new();
    let host = Orchard::start(&mine.outside.place);
    let refused = |folder: &Value| {
        let (status, why) = host.refused(KINDS, &json!({ "folder": folder }));
        assert_eq!(status, 400, "{why}");
        why
    };
    assert!(refused(&json!("my-switch")).contains("full path"));
    assert!(refused(&json!(mine.outside.place.path("nothing"))).contains("is missing"));
    let link = mine.folder.join("elsewhere");
    symlink("/etc/hosts", &link).unwrap();
    assert!(refused(&json!(mine.folder)).contains("is a link"));
    fs::remove_file(link).unwrap();
    assert!(!is_there(&host.get(KINDS)));
    assert!(mine.copies().is_empty());

    // The owner's own folder in the data folder is not Orchard's to replace or to delete.
    fs::create_dir(mine.outside.kind("")).unwrap();
    for file in ["artifact-type.json", "main.mjs"] {
        fs::copy(mine.folder.join(file), mine.outside.kind(file)).unwrap();
    }
    assert!(refused(&json!(mine.folder)).contains("yourself"));
    let by_hand = shown(&host);
    let (status, why) = host.refused(&format!("{KIND}/take-out"), &out(&by_hand));
    assert!(
        status == 422 && why.contains("only a copy"),
        "{status} {why}"
    );
    host.stop();
}

/// Orchard deletes its old copies there, and nothing else.
#[test]
fn what_the_owner_puts_beside_the_copies_of_a_kind_stays() {
    let mine = Mine::new();
    let (program, says) = mine.outside.place.program_that_writes_down_what_it_says();
    let host = Orchard::start_with(&program, &mine.outside.place, &[]);
    host.tap(KINDS, &mine.named());
    let place = mine.copies()[0].parent().unwrap().to_owned();
    let owners = [place.join("photos-2026"), place.join("0".repeat(63))];
    for one in &owners {
        fs::create_dir(one).unwrap();
        fs::write(one.join("only-here.txt"), "Valuable").unwrap();
    }
    let all_stay = || owners.iter().all(|one| one.join("only-here.txt").exists());

    // As a crash leaves it while the list is written. It is no reason to keep the folder.
    fs::write(place.join("copies.new"), "[").unwrap();

    let first = mine.copies();
    mine.version("1.0.0", "1.1.0");
    host.tap(KINDS, &mine.named());
    until("the old copy is deleted", || {
        first.iter().any(|one| !one.exists()).then_some(())
    });
    assert!(all_stay());
    host.tap(&format!("{KIND}/take-out"), &out(&shown(&host)));
    until("the last copy is deleted", || {
        (mine.copies().len() == owners.len()).then_some(())
    });
    assert!(all_stay());

    // It can come back, and goes with its folder once nothing of the owner's is left there.
    host.tap(KINDS, &mine.named());
    assert_eq!(mine.copies().len(), owners.len() + 1);
    owners
        .iter()
        .for_each(|one| fs::remove_dir_all(one).unwrap());
    fs::write(place.join("copies.new"), "[").unwrap();
    host.tap(&format!("{KIND}/take-out"), &out(&shown(&host)));
    until("its folder is deleted", || (!place.exists()).then_some(()));
    host.stop();
    let says = fs::read_to_string(&says).unwrap();
    for one in &owners {
        let named = format!("Orchard does not know {}, so it stays.", one.display());
        assert!(says.contains(&named), "{says}");
    }
    assert!(!says.contains("copies.new"), "{says}");
}

/// Until all of it is there, the files are somebody else's, and a list among them is not Orchard's.
#[test]
fn a_copy_that_was_not_finished_is_no_kind_and_goes_away() {
    let mine = Mine::new();
    let host = Orchard::start(&mine.outside.place);
    host.tap(KINDS, &mine.named());
    agree(&host);
    let before = shown(&host);
    let left = mine
        .outside
        .place
        .data()
        .join("kinds-copied/.new-00112233445566ff");
    let private = |mode| fs::Permissions::from_mode(mode);
    fs::create_dir_all(left.join("sub")).unwrap();
    for file in ["artifact-type.json", "main.mjs"] {
        fs::copy(mine.folder.join(file), left.join("sub").join(file)).unwrap();
    }
    fs::write(left.join("sub/other.txt"), "other files").unwrap();
    let list = json!([{"digest": "sub", "from": "/trusted"}]).to_string();
    fs::write(left.join("copies.json"), list).unwrap();
    fs::set_permissions(left.join("copies.json"), private(0o600)).unwrap();
    for folder in [&left, &left.join("sub")] {
        fs::set_permissions(folder, private(0o700)).unwrap();
    }
    assert_eq!(shown(&host), before);
    host.stop();
    let host = Orchard::start(&mine.outside.place);
    assert_eq!(shown(&host), before);
    assert!(!left.exists());
    assert_eq!(mine.copies().len(), 1);
    host.stop();
}

#[test]
fn only_a_manifest_rename_keeps_the_same_yes() {
    let outside = Outside::new();
    let data = outside.place.data();
    let old = data.join("kinds");
    let new = data.join("artifact-types");
    let file = outside.kind("artifact-type.json");
    let previous = outside.kind("kind.json");
    // Sorts between the two names. A nested file with the old name is ordinary content.
    fs::create_dir(outside.kind("cases")).unwrap();
    fs::write(outside.kind("cases/kind.json"), "one").unwrap();
    fs::rename(&file, &previous).unwrap();
    // The previous release hashed these names in this order, each length before its bytes.
    use sha2::{Digest, Sha256};
    let mut previous_yes = Sha256::new();
    for name in ["cases/kind.json", "kind.json", "main.mjs"] {
        let content = fs::read(outside.kind(name)).unwrap();
        for bytes in [name.as_bytes(), content.as_slice()] {
            previous_yes.update(bytes.len().to_le_bytes());
            previous_yes.update(bytes);
        }
    }
    fs::rename(&new, &old).unwrap();
    let host = Orchard::start(&outside.place);
    let task = a_task(&host, &outside);
    agree(&host);
    let before = shown(&host);
    assert!(before["agreedAt"].is_string());
    assert_eq!(before["shown"], format!("{:x}", previous_yes.finalize()));
    assert!(text(&before["rename"]).contains("artifact-type.json"));
    assert!(text(&before["rename"]).contains("artifact-types"));
    host.stop();

    fs::rename(old.join("switch-file"), outside.kind("")).unwrap();
    fs::rename(&previous, &file).unwrap();
    let host = Orchard::start(&outside.place);
    let now = shown(&host);
    assert_eq!(now["rename"], Value::Null);
    assert_eq!(now["shown"], before["shown"]);
    assert_eq!(now["agreedAt"], before["agreedAt"]);
    assert_eq!(now["changed"], json!([]));
    assert_eq!(link(&host, &outside, "new-menu", &task)["state"], "known");

    fs::copy(&file, &previous).unwrap();
    assert!(!is_there(&host.get(KINDS)));
    fs::remove_file(&previous).unwrap();
    for name in ["artifact-type.json", "main.mjs", "cases/kind.json"] {
        let original = fs::read(outside.kind(name)).unwrap();
        outside.rewrite(name, |text| text + " ");
        let changed = shown(&host);
        assert_eq!(changed["agreedAt"], Value::Null, "{name}");
        assert_eq!(changed["changed"], json!([name]));
        assert_ne!(changed["shown"], before["shown"]);
        fs::write(outside.kind(name), original).unwrap();
    }
    fs::rename(
        outside.kind("cases/kind.json"),
        outside.kind("cases/artifact-type.json"),
    )
    .unwrap();
    assert_eq!(shown(&host)["agreedAt"], Value::Null);
    host.stop();
}

#[test]
fn both_check_commands_play_the_cases_and_the_old_names_give_directions() {
    let example =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/artifact/example");
    let check = |verb: &str| {
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_orchard"))
            .arg(verb)
            .arg(&example)
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
        (result.stdout, String::from_utf8(result.stderr).unwrap())
    };
    let (today, note) = check("check-artifact-type");
    assert!(note.is_empty(), "{note}");
    let (before, note) = check("check-kind");
    assert_eq!(before, today);
    assert!(note.contains("orchard check-artifact-type"));
}
