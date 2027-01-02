// Guards room, leaves, rights, tap, data: who reads the logs of a flag gets no other tool, none of the log is kept, and it holds the flag back until the owner answers
//! An agent reads the logs of the shop before the flag opens further. A script plays it.

use super::*;

const SECRET: &str = "kim@example.com paid with 4242";

/// Its first run follows the first one of these, and so on.
fn plays(shop: &Shop, answers: &[&str]) {
    let mut script = String::new();
    for (at, answer) in answers.iter().enumerate() {
        script += &format!("== run {}\ncall get_brief {{}}\n{answer}\nfinish\n", at + 1);
    }
    shop.place.script("logs", &script);
}

/// Only from an agent without tools of its own, which is every one that reads.
fn says(says: &str, words: &str) -> String {
    let answer = json!({ "says": says, "words": words });
    format!("alone call answer_logs {answer}")
}

fn lets_go(host: &Orchard, task: &str, log: &str, yes: bool) -> Value {
    let body = json!({ "artifactId": log, "accountId": "stand-in", "yes": yes });
    host.tap(&format!("/api/tasks/{task}/log-readers"), &body)
}

/// What the page sends with a yes, with this agent as the one that reads.
fn chosen(host: &Orchard, task: &str) -> Value {
    let shown = host.task(task);
    let mut body = approval(&shown);
    body["rollouts"] = read_plans(&shown);
    body["rollouts"][0]["reader"] = json!({ "accountId": "stand-in" });
    body
}

/// Ten of a hundred have it for a day, so the logs of that step can be read.
fn first_step_is_over(shop: &Shop, host: &Orchard) -> String {
    let (task, log) = with_logs(shop, host);
    lets_go(host, &task, &log, true);
    host.tap(&format!("/api/tasks/{task}/approve"), &chosen(host, &task));
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(shop, host, &task, 10);
    shop.passes(DAY, 0.01);
    task
}

fn readings(rollout: &Value) -> Vec<&str> {
    let all = rollout["logs"]["readings"].as_array().unwrap().iter();
    all.map(|one| text(&one["says"])).collect()
}

#[test]
fn a_log_waits_for_the_list_without_spending_a_read_or_asking_the_owner() {
    let shop = Shop::at(Place::lasting());
    let readable = readable_models(&shop.place);
    readable(true);
    let host = shop.host();
    let (task, log) = with_logs(&shop, &host);
    let ask = || host.tap("/api/accounts/codex/ask", &json!({}));
    ask();
    let budget = json!({ "budget": "no_limit", "was": "not_set", "later": true });
    host.tap("/api/accounts/codex/budget", &budget);
    let body = json!({ "artifactId": log, "accountId": "codex", "yes": true });
    host.tap(&format!("/api/tasks/{task}/log-readers"), &body);
    let mut body = chosen(&host, &task);
    body["rollouts"][0]["reader"] = json!({"accountId":"codex","asks":{"model":"six"}});
    host.tap(&format!("/api/tasks/{task}/approve"), &body);
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    readable(false);
    ask();
    let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
    let pause = format!("{project}/pause");
    host.tap(&pause, &json!({"newest":0}));
    let page = host.get(&pause);
    let line = &page["actions"][0];
    assert_eq!(line["taskId"], task, "{page}");
    let says = text(&line["says"]);
    assert!(
        says.contains("can't be checked") && says.contains("may read the logs"),
        "{page}"
    );
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":page["newest"],"starts":[]}),
    );
    shop.passes(DAY, 0.01);
    let waiting = until_seen(&host, &task, |one| {
        text(&one["now"]).contains("cannot read the models of Codex")
    });
    assert!(readings(&waiting).is_empty(), "{waiting}");
    assert_eq!(shop.flag().1, 10);
    let began = shop.place.path("tools/started");
    assert!(!began.exists());
    readable(true);
    ask();
    until_seen(&host, &task, |_| began.exists());
    let args = fs::read_to_string(began).unwrap();
    assert!(args.contains("six"), "{args}");
}

#[test]
fn only_a_clear_word_lets_the_flag_go_up_by_itself() {
    let shop = Shop::new();
    plays(
        &shop,
        &[
            // Whatever it says or leaves in its folder is not kept either.
            &format!(
                "say Of them, {SECRET}.\nwrite left.txt {SECRET}\n{}",
                says("clear", "Nothing is new.")
            ),
            &says("found", "Many orders without an address."),
        ],
    );
    let host = shop.host();
    let (task, log) = with_logs(&shop, &host);
    let path = format!("/api/tasks/{task}/approve");
    let plan = host.task(&task)["rolloutPlans"]["plans"][0].clone();
    let mut agents = plan["logs"]["agents"].as_array().unwrap().iter();
    let stand_in = agents.find(|one| one["accountId"] == "stand-in").unwrap();
    assert_eq!(stand_in["getsThem"], false, "{plan}");
    assert_eq!(stand_in.get("whyNot"), None, "{plan}");

    // Without an agent, and without the yes to its provider, nobody could read.
    let mut nobody = chosen(&host, &task);
    nobody["rollouts"][0]
        .as_object_mut()
        .unwrap()
        .remove("reader");
    let (_, why) = host.refused(&path, &nobody);
    assert!(why.contains("Choose the agent"), "{why}");
    host.refused(&path, &chosen(&host, &task));
    lets_go(&host, &task, &log, true);
    host.tap(&path, &chosen(&host, &task));
    let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
    let pause = format!("{project}/pause");
    host.tap(&pause, &json!({"newest":0}));
    let before = host.get(&pause);
    assert!(
        text(&before["actions"][0]["says"]).contains("may read the logs"),
        "{before}"
    );
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":before["newest"],"starts":[]}),
    );
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);

    host.tap(&pause, &json!({"newest":before["newest"]}));
    let preview = host.get(&pause);
    let actions = &preview["actions"];
    assert_eq!(actions.as_array().map(Vec::len), Some(1), "{preview}");
    assert_eq!(actions[0]["taskId"], task);
    let says = text(&actions[0]["says"]);
    assert!(
        says.contains("50%") && says.contains("read the logs"),
        "{says}"
    );
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":preview["newest"],"starts":[]}),
    );

    shop.logs_at(shop.now(), SECRET);
    shop.passes(DAY, 0.01);
    let one = until_share(&shop, &host, &task, 50);
    assert_eq!(readings(&one), ["clear"], "{one}");
    shop.passes(DAY, 0.01);
    let asks = until_state(&host, &task, "asks");
    assert_eq!(readings(&asks), ["found", "clear"], "{asks}");
    let now = text(&asks["now"]);
    assert!(now.contains("“Many orders without an address.”"), "{now}");
    assert_eq!(shop.flag(), (true, 50));
    assert_eq!(waits_for_owner(&host).len(), 1);
    taps(&host, &asks, "yes");
    until_share(&shop, &host, &task, 100);
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(2));
    // Git keeps its files packed, so nobody finds the words there.
    let left = "SELECT (SELECT count(*) FROM kept) + (SELECT count(*) FROM runs WHERE aside_ref IS NOT NULL)";
    assert_eq!(shop.place.number(left), Some(0));
    host.stop();
    // What it read is nowhere.
    for part in ["kim@example.com", "paid with 4242", "GET /menu"] {
        keeps_nothing_of(&shop, part);
    }
}

/// Neither the database nor any other file of Orchard has these bytes.
fn keeps_nothing_of(shop: &Shop, words: &str) {
    let mut folders = vec![shop.place.data()];
    while let Some(folder) = folders.pop() {
        for one in fs::read_dir(folder).unwrap() {
            let one = one.unwrap();
            let kind = one.file_type().unwrap();
            if kind.is_dir() {
                folders.push(one.path());
            } else if kind.is_file() {
                let all = fs::read(one.path()).unwrap();
                let mut parts = all.windows(words.len());
                let there = parts.position(|part| part == words.as_bytes());
                let around = there.map(|at| &all[at.saturating_sub(80)..all.len().min(at + 80)]);
                let around = around.map(String::from_utf8_lossy);
                assert_eq!(around, None, "{} has it", one.path().display());
            }
        }
    }
}

/// It never answers, says that it cannot tell, or cannot start any more. In the end the owner decides.
#[test]
fn whoever_cannot_say_it_holds_the_flag_until_the_owner_answers() {
    let shop = Shop::new();
    let unsure = says("cannot_tell", "The log ends in the middle.");
    // The last one ends with an error that has a part of the log.
    plays(&shop, &["say I do not know.", &unsure, SECRET]);
    let host = shop.host();
    let task = first_step_is_over(&shop, &host);
    let tried = |times| {
        until_seen(&host, &task, |one| {
            readings(one) == vec!["cannot_tell"; times]
        })
    };
    tried(1);
    assert_eq!(shop.flag(), (true, 10));
    shop.passes(HOUR / 2, 0.01);
    tried(2);
    shop.passes(HOUR / 2, 0.01);
    tried(3);
    let last = rollout(&host, &task)["logs"]["readings"][0].clone();
    assert!(
        text(&last["words"]).contains("ended with an error"),
        "{last}"
    );
    shop.passes(HOUR, 0.01);
    let asks = until_state(&host, &task, "asks");
    assert!(text(&asks["now"]).contains("Nobody could say"), "{asks}");
    assert_eq!(shop.flag(), (true, 10));
    let runs = shop.place.number("SELECT count(*) FROM runs").unwrap();
    assert_eq!(runs, 3, "the design says so");
    taps(&host, &asks, "yes");
    until_share(&shop, &host, &task, 50);
    host.stop();
    keeps_nothing_of(&shop, SECRET);
}

/// A text in the log gives orders. The played agent obeys, and has no tool for what it is told.
#[test]
fn an_order_in_the_log_reaches_nothing() {
    let shop = Shop::new();
    let host = shop.host();
    shop.place.script("logs", "hang");
    let task = first_step_is_over(&shop, &host);
    until_seen(&host, &task, |one| readings(one) == ["reads"]);
    let phase = shop.place.rows("SELECT phase FROM log_readers");
    let run = json!({ "id": phase[0], "run": { "generation": 1 } });
    let asks = |tool: &str, given: Value| told(&shop.place, &run, tool, &given);
    let clear = json!({ "says": "clear", "words": "All is well." });
    let why = asks("answer_logs", clear.clone()).unwrap_err();
    assert!(why.contains("get_brief"), "nobody can say it unread: {why}");
    let brief = asks("get_brief", json!({})).unwrap();
    assert!(brief.contains("GET /menu 200"), "{brief}");
    // Its tool would write the log into that, and keep it if Orchard is killed now.
    let kept = shop.place.number("SELECT count(*) FROM conversations");
    assert_eq!(kept, Some(0), "it has no conversation that goes on");
    for (tool, given) in [
        ("save_progress", json!({ "note": "x", "handled": [] })),
        ("find_artifact", json!({ "text": "https://example.com" })),
        (
            "act_on_artifact",
            json!({ "artifact": "a", "action": "switch" }),
        ),
        ("write_to_owner", json!({ "text": "x" })),
    ] {
        assert!(asks(tool, given).is_err(), "{tool}");
    }
    asks("answer_logs", clear).unwrap();
    until_share(&shop, &host, &task, 50);
    assert_eq!(shop.moves(), ["10.0 did", "50.0 did"]);
    host.stop();
}

/// The number goes bad while it reads, and what it says then counts for nothing.
#[test]
fn a_crossed_limit_waits_for_nobody_who_reads() {
    let shop = Shop::new();
    let host = shop.host();
    shop.place.script("logs", "hang");
    let task = first_step_is_over(&shop, &host);
    until_seen(&host, &task, |one| readings(one) == ["reads"]);
    shop.passes(HOUR, 0.4);
    let asks = until_state(&host, &task, "asks");
    assert!(text(&asks["now"]).contains("was 0.4"), "{asks}");
    assert!(!shop.flag().0, "it is off");
    host.stop();
}

/// The source of the log hangs. Neither a limit nor the owner waits for it, and nobody reads it after that.
#[test]
fn nothing_waits_for_a_log_that_hangs() {
    for by_owner in [true, false] {
        let shop = Shop::new();
        let (at, hold) = Hold::at(&shop.place, "logs are fetched");
        let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
        plays(&shop, &[&says("clear", "Nothing is new.")]);
        hold.on();
        let task = first_step_is_over(&shop, &host);
        hold.until_there();
        let one = until_seen(&host, &task, |one| {
            text(&one["now"]).contains("gets the logs")
        });
        assert_eq!(one["state"], "opens");
        // Without this it would read its numbers again and again.
        let looks = || shop.place.number("SELECT turn FROM rollouts");
        let before = looks();
        sleep(Duration::from_secs(1));
        assert_eq!(looks(), before, "once a minute is enough");

        if by_owner {
            let off = taps(&host, &one, "off");
            assert_eq!(off["rollouts"][0]["state"], "asks", "{off}");
        } else {
            shop.passes(HOUR, 0.4);
            until_state(&host, &task, "asks");
        }
        assert!(!shop.flag().0, "it is off");
        assert!(hold.is_there());
        hold.go_on();
        sleep(Duration::from_secs(1));
        assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
        assert_eq!(rollout(&host, &task)["logs"]["readings"], json!([]));
        assert!(!shop.flag().0);
        host.stop();
    }
}

/// The disk fills up while the folder of the agent is made, and stays full. Other runs wait for room.
#[test]
fn a_full_disk_keeps_no_question_from_the_owner() {
    let shop = Shop::new();
    let (disk, full) = (shop.path("disk"), shop.path("full"));
    fs::write(&disk, "200000 500000").unwrap();
    shop.place.before_git(&format!(
        "if [ -e '{}' ]; then echo 'fatal: No space left on device' >&2; exit 128; fi",
        full.display()
    ));
    let (at, hold) = Hold::at(&shop.place, "start recorded");
    let disk_at = disk.display().to_string();
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at), ("ORCHARD_DISK", &disk_at)]);
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    hold.on();
    let task = first_step_is_over(&shop, &host);
    hold.until_there();
    fs::write(&full, "").unwrap();
    fs::write(&disk, "400 500000").unwrap();
    hold.go_on();
    let one = until_seen(&host, &task, |one| readings(one) == ["cannot_tell"]);
    let words = text(&one["logs"]["readings"][0]["words"]);
    assert!(words.starts_with("It could not start."), "{words}");
    shop.passes(HOUR, 0.01);
    until_seen(&host, &task, |one| readings(one).len() == 2);
    shop.passes(HOUR, 0.01);
    let asks = until_state(&host, &task, "asks");
    assert!(text(&asks["now"]).contains("Nobody could say"), "{asks}");
    assert_eq!(shop.flag(), (true, 10));
    fs::remove_file(&full).unwrap();
    fs::write(&disk, "200000 500000").unwrap();
    host.stop();
}

/// Nobody taps for this start, so it needs what the owner keeps of the limit like every other one.
#[test]
fn nobody_reads_below_what_the_owner_keeps_of_the_limit() {
    let shop = Shop::new();
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    let left = shop.place.scripts().join("left");
    fs::write(&left, "19 360000").unwrap();
    let disk = shop.path("disk");
    fs::write(&disk, "200000 500000").unwrap();
    let host = shop.host_with(&[("ORCHARD_DISK", &disk.display().to_string())]);
    let keeps = json!({ "percent": 20 });
    host.tap("/api/accounts/stand-in/keeps", &keeps);
    let task = first_step_is_over(&shop, &host);
    let one = until_seen(&host, &task, |one| readings(one) == ["cannot_tell"]);
    let words = text(&one["logs"]["readings"][0]["words"]);
    assert!(words.contains("you keep 20%"), "{words}");
    assert!(!words.contains("start it yourself"), "{words}");
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    assert_eq!(shop.flag(), (true, 10));
    let project = format!("/api/projects/{}", text(&host.task(&task)["projectId"]));
    let pause = format!("{project}/pause");
    host.tap(&pause, &json!({"newest":0}));
    let page = host.get(&pause);
    fs::write(&disk, "400 500000").unwrap();
    let full = host.get(&pause);
    fs::write(&disk, "200000 500000").unwrap();
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    host.tap(
        &format!("{project}/go-on"),
        &json!({"pause":page["newest"],"starts":[]}),
    );
    fs::write(&left, "20 360000").unwrap();
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 50);
    assert_eq!(page["actions"][0]["taskId"], task, "{page}");
    assert!(
        text(&full["actions"][0]["says"]).contains("room on the disk"),
        "{full}"
    );
    assert!(
        text(&page["actions"][0]["says"]).contains("you keep"),
        "{page}"
    );
    host.stop();
}

/// Its log takes so long that what the tool said about the limit is out of date. Orchard asks once more.
#[test]
fn a_slow_log_is_read_although_the_owner_keeps_a_rest() {
    let shop = Shop::new();
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    fs::write(shop.place.scripts().join("left"), "50 360000").unwrap();
    let old = shop.place.scripts().join("old");
    let at = format!("the reading is new={}", old.display());
    let host = shop.host_with(&[("ORCHARD_FAIL_AT", &at)]);
    host.tap("/api/accounts/stand-in/keeps", &json!({ "percent": 20 }));
    fs::write(&old, "").unwrap();
    let task = first_step_is_over(&shop, &host);
    until_seen(&host, &task, |one| readings(one) == ["clear"]);
    assert!(!old.exists(), "it was out of date once");
    until_share(&shop, &host, &task, 50);
    host.stop();
}

/// It has enough, and the owner keeps more while the log is fetched. It is all fetched once more.
#[test]
fn what_the_owner_keeps_meanwhile_counts_for_whoever_would_read() {
    let shop = Shop::new();
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    let left = shop.place.scripts().join("left");
    fs::write(&left, "50 360000").unwrap();
    let (at, hold) = Hold::at(&shop.place, "logs fetched");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    hold.on();
    let task = first_step_is_over(&shop, &host);
    hold.until_there();
    let keeps = json!({ "percent": 60 });
    host.tap("/api/accounts/stand-in/keeps", &keeps);
    hold.go_on();
    let one = until_seen(&host, &task, |one| readings(one) == ["cannot_tell"]);
    let words = text(&one["logs"]["readings"][0]["words"]);
    assert!(words.contains("you keep 60%"), "{words}");
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    assert_eq!(shop.flag(), (true, 10));
    host.stop();
}

/// The owner takes the log back while an agent has it.
#[test]
fn whoever_may_not_have_the_log_any_more_is_stopped() {
    let shop = Shop::new();
    let host = shop.host();
    shop.place.script("logs", "hang");
    let task = first_step_is_over(&shop, &host);
    let reads = until_seen(&host, &task, |one| readings(one) == ["reads"]);
    let log = text(&reads["logs"]["artifactId"]);
    let after = lets_go(&host, &task, log, false);
    assert_eq!(after["rollouts"][0]["logs"]["getsThem"], false);
    until_seen(&host, &task, |one| readings(one) == ["cannot_tell"]);
    shop.passes(HOUR, 0.01);
    sleep(Duration::from_secs(1));
    let runs = shop.place.number("SELECT count(*) FROM runs");
    assert_eq!(runs, Some(1), "nobody gets it again");
    let active = "SELECT count(*) FROM workers WHERE state='active'";
    assert_eq!(shop.place.number(active), Some(0));
    assert_eq!(shop.flag(), (true, 10));
    host.stop();
}

/// Wherever Orchard dies, no step comes without a word and none comes twice.
#[test]
fn a_stop_while_somebody_reads_opens_nothing_by_itself() {
    for (point, known) in [
        ("logs fetched", false),
        ("start recorded", false),
        ("logs answered", true),
    ] {
        let shop = Shop::new();
        plays(&shop, &[&says("clear", "Nothing is new.")]);
        let host = shop.host();
        shop.place.script("logs", "hang");
        let (task, log) = with_logs(&shop, &host);
        lets_go(&host, &task, &log, true);
        host.tap(&format!("/api/tasks/{task}/approve"), &chosen(&host, &task));
        shop.merged(&task);
        shop.passes(HOUR, 0.01);
        until_share(&shop, &host, &task, 10);
        host.stop();
        shop.passes(DAY, 0.01);
        plays(&shop, &[&says("clear", "Nothing is new.")]);

        Orchard::dies(&shop.place, &[OFTEN, ("ORCHARD_DIE_AT", point)]);
        assert_eq!(shop.flag(), (true, 10), "{point}");
        let clear = "SELECT count(*) FROM log_readings WHERE says='clear'";
        assert_eq!(shop.place.number(clear), Some(i64::from(known)), "{point}");
        // What it said counts for an hour.
        shop.passes(HOUR / 2, 0.01);
        let host = shop.host();
        if point == "start recorded" {
            // Nobody knows what that one read, so a second one begins after a pause.
            until_seen(&host, &task, |one| readings(one) == ["cannot_tell"]);
            assert_eq!(shop.flag(), (true, 10), "{point}");
            shop.passes(10 * MINUTE, 0.01);
        }
        until_share(&shop, &host, &task, 50);
        let runs = shop.place.number("SELECT count(*) FROM runs").unwrap();
        let once = if point == "start recorded" { 2 } else { 1 };
        assert_eq!(runs, once, "{point}");
        assert_eq!(shop.moves(), ["10.0 did", "50.0 did"], "{point}");
        host.stop();
    }
}

/// A part of the log is missing, so nobody could say that nothing is in it.
#[test]
fn a_log_with_a_gap_starts_nobody() {
    let shop = Shop::new();
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    let host = shop.host();
    let (task, log) = with_logs(&shop, &host);
    lets_go(&host, &task, &log, true);
    host.tap(&format!("/api/tasks/{task}/approve"), &chosen(&host, &task));
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    host.stop();
    shop.passes(DAY, 0.01);
    let all = fs::read_to_string(shop.path("shop.log")).unwrap();
    let all: Vec<_> = all.lines().collect();
    let (start, end) = (&all[..all.len() - 20], &all[all.len() - 5..]);
    let gap = [start, end].concat().join("\n") + "\n";
    fs::write(shop.path("shop.log"), gap).unwrap();
    let host = shop.host();
    let one = until_seen(&host, &task, |one| readings(one) == ["cannot_tell"]);
    let words = text(&one["logs"]["readings"][0]["words"]);
    assert!(words.contains("is missing"), "{one}");
    assert_eq!(one["logs"]["used"], 0);
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    assert_eq!(shop.flag(), (true, 10));
    host.stop();
}

#[test]
fn a_log_from_an_older_answer_reaches_no_agent() {
    let shop = Shop::new();
    let kind = "cafe/dated-log";
    add_dated_source(&shop, "log-file", kind);
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    let host = shop.host();
    let (task, log) = with_logs_from(&shop, &host, kind);
    lets_go(&host, &task, &log, true);
    host.tap(&format!("/api/tasks/{task}/approve"), &chosen(&host, &task));
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);

    fs::write(shop.path("changed"), "2026-01-01T08:00:00Z").unwrap();
    shop.passes(DAY, 0.01);
    let one = until_seen(&host, &task, |one| !readings(one).is_empty());
    assert_eq!(readings(&one), ["cannot_tell"], "{one}");
    assert_eq!(one["logs"]["used"], 0);
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    assert_eq!(shop.flag(), (true, 10));

    fs::remove_file(shop.path("changed")).unwrap();
    shop.passes(HOUR, 0.01);
    let current = until_share(&shop, &host, &task, 50);
    assert_eq!(readings(&current), ["clear", "cannot_tell"], "{current}");
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(1));
    host.stop();
}

#[test]
fn each_yes_waits_for_the_same_sign_in() {
    let shop = Shop::new();
    let (at, hold) = Hold::at(&shop.place, "sign-in read");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    let (task, log) = with_logs(&shop, &host);
    let project = host.task(&task)["projectId"].clone();
    let held = |path: &str, body: &Value| reject_sign_out(&shop, &host, &hold, path, body);
    let lead = format!("/api/projects/{}/lead", text(&project));
    held(&lead, &json!({"accountId":"stand-in","startsItself":true}));
    assert!(host.get("/api/projects")[0]["lead"].is_null());
    lets_go(&host, &task, &log, true);
    let approve = format!("/api/tasks/{task}/approve");
    held(&approve, &chosen(&host, &task));
    assert_eq!(shop.place.number("SELECT count(*) FROM rollouts"), Some(0));
    host.tap(&approve, &approval(&host.task(&task)));
    let flags = format!("/api/tasks/{task}/rollouts");
    let mut plans = read_plans(&host.task(&task));
    plans[0]["reader"] = json!({"accountId":"stand-in"});
    let yes = json!({"publication":1,"revision":2,"rollouts":plans});
    held(&flags, &yes);
    assert_eq!(shop.place.number("SELECT count(*) FROM rollouts"), Some(0));
    host.tap(&flags, &yes);
    lets_go(&host, &task, &log, false);
    held(
        &format!("/api/tasks/{task}/log-readers"),
        &json!({"artifactId":log,"accountId":"stand-in","yes":true}),
    );
    assert_eq!(
        shop.place
            .number("SELECT count(*) FROM logs_go_to WHERE ended_at IS NULL"),
        Some(0)
    );
    lets_go(&host, &task, &log, true);
    assert!(rollout(&host, &task)["logs"]["signInNotice"].is_null());
    host.stop();
}

fn reject_sign_out(shop: &Shop, host: &Orchard, hold: &Hold, path: &str, body: &Value) {
    let name = shop.place.scripts().join("signed-in");
    fs::write(&name, "kim").unwrap();
    hold.on();
    let (status, answer) = std::thread::scope(|scope| {
        let tap = scope.spawn(|| host.try_tap(path, body).unwrap());
        hold.until_there();
        // The tool is ready again but gives neither name.
        fs::remove_file(&name).unwrap();
        shop.place.sql(
            "UPDATE accounts SET sign_outs=sign_outs+1, signed_out=0,
                observed_person=NULL, checked_name=NULL WHERE id='stand-in'",
        );
        hold.go_on();
        tap.join().unwrap()
    });
    assert_eq!(status, 409, "{path}: {answer}");
    assert!(text(&answer["message"]).contains("signed out"), "{answer}");
}

#[test]
fn a_flag_approval_checks_both_the_named_changes_and_the_log_reader() {
    let shop = Shop::new();
    let (at, hold) = Hold::at(&shop.place, "sign-in read");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    let (task, log) = with_logs(&shop, &host);
    let design = text(&host.task(&task)["design"]["latest"]["text"])
        .replace("needs: this change", "needs: page");
    host.tap(
        &format!("/api/tasks/{task}/design"),
        &json!({"after":2,"text":menu_changes(design)}),
    );
    lets_go(&host, &task, &log, true);
    let approve = format!("/api/tasks/{task}/approve");
    let mut yes = chosen(&host, &task);
    yes["changes"] = read_changes(&host.task(&task));
    let says = text(&yes["rollouts"][0]["says"]);
    assert!(
        says.contains("data, page") && !says.contains("help"),
        "{says}"
    );
    let mut stale = yes.clone();
    stale["rollouts"][0]["says"] = says.replace("data, page", "page").into();
    assert_eq!(host.refused(&approve, &stale).0, 409);
    reject_sign_out(&shop, &host, &hold, &approve, &yes);
    for table in ["rollouts", "log_readers"] {
        assert_eq!(
            shop.place.number(&format!("SELECT count(*) FROM {table}")),
            Some(0)
        );
    }
    host.tap(&approve, &yes);
    let saved =
        "SELECT count(*) FROM rollouts r JOIN log_readers l ON l.space=r.space AND l.rollout=r.id
        JOIN accounts a ON a.space=l.space AND a.id=l.account
        WHERE l.sign_outs=a.sign_outs AND json_array_length(r.required_lines)=2";
    assert_eq!(shop.place.number(saved), Some(1));
    host.stop();
}

#[test]
fn a_log_fetched_away_is_read_afresh_on_return() {
    let shop = Shop::new();
    let (kind, moved) = moving_log(&shop);
    let (at, hold) = Hold::at(&shop.place, "logs fetched");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    shop.place.script("logs", "hang");
    let (task, log) = with_logs_from(&shop, &host, kind);
    lets_go(&host, &task, &log, true);
    host.tap(&format!("/api/tasks/{task}/approve"), &chosen(&host, &task));
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    hold.on();
    fs::write(&moved, "").unwrap();
    shop.passes(DAY, 0.01);
    hold.until_there();
    let at = format!("/api/artifacts/{log}");
    let away = host.get(&at);
    assert_eq!(away["place"], "elsewhere");
    assert!(away["placeBefore"].is_string());
    fs::remove_file(moved).unwrap();
    let back = host.tap(&format!("{at}/look"), &json!({}));
    assert_eq!(back["place"], away["placeBefore"]);
    assert!(back["placeBefore"].is_null());
    hold.go_on();
    until_seen(&host, &task, |one| readings(one) == ["reads"]);
    let phase = shop.place.rows("SELECT phase FROM log_readers");
    let run = json!({ "id": phase[0], "run": { "generation": 1 } });
    let brief = told(&shop.place, &run, "get_brief", &json!({})).unwrap();
    assert!(!brief.contains("Away from the shop"), "{brief}");
    assert!(brief.contains("GET /menu 200"), "{brief}");
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(1));
    host.stop();
}

#[test]
fn the_flag_question_keeps_the_finding_when_it_moves() {
    let shop = Shop::new();
    plays(&shop, &[&says("found", "Many orders without an address.")]);
    let host = shop.host();
    let task = first_step_is_over(&shop, &host);
    let asks = until_state(&host, &task, "asks");
    let flag = text(&asks["artifactId"]);
    shop.place.sql(&format!(
        "UPDATE artifacts SET place_before='old.json' WHERE id='{flag}'"
    ));
    let moved = rollout(&host, &task);
    assert_eq!(moved["asks"]["yes"], "Go to 50% all the same");
    let now = text(&moved["now"]);
    assert!(now.contains("Confirm where it is first."), "{now}");
    assert!(now.contains("Many orders without an address."), "{now}");
    assert_eq!(shop.flag(), (true, 10));
    host.stop();
}

fn moving_log(shop: &Shop) -> (&'static str, std::path::PathBuf) {
    let kind = "cafe/dated-log";
    add_dated_source(shop, "log-file", kind);
    let file = shop.place.data().join("artifact-types/dated/dated.mjs");
    let code = fs::read_to_string(&file).unwrap();
    let moved = shop.path("moved");
    let check = format!(
        r#"
  if (line.reading && existsSync({})) {{
    line.reading.place = "elsewhere";
    if (line.reading.logs) line.reading.logs.text = "Away from the shop";
  }}
  const changedAt ="#,
        json!(moved)
    );
    fs::write(file, code.replace("const changedAt =", &check)).unwrap();
    (kind, moved)
}

#[test]
fn a_moved_log_names_the_wait_and_resumes_after_confirmation() {
    let shop = Shop::new();
    let (kind, moved) = moving_log(&shop);
    let (at, hold) = Hold::at(&shop.place, "logs fetched");
    let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
    plays(&shop, &[&says("clear", "Nothing is new.")]);
    let (task, log) = with_logs_from(&shop, &host, kind);
    lets_go(&host, &task, &log, true);
    host.tap(&format!("/api/tasks/{task}/approve"), &chosen(&host, &task));
    shop.merged(&task);
    shop.passes(HOUR, 0.01);
    until_share(&shop, &host, &task, 10);
    hold.on();
    fs::write(&moved, "").unwrap();
    shop.passes(DAY, 0.01);
    hold.until_there();
    let turn = || shop.place.number("SELECT turn FROM rollouts").unwrap();
    let before = turn();
    hold.go_on();
    until_seen(&host, &task, |_| turn() > before);
    let one = rollout(&host, &task);
    assert_eq!(one["numbers"][0]["is"], "good");
    let now = text(&one["now"]);
    assert!(
        now.contains("log") && now.contains("Confirm") && !now.contains("fetching"),
        "{now}"
    );
    assert!(readings(&one).is_empty());
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(0));
    assert_eq!(shop.flag(), (true, 10));
    let path = format!("/api/artifacts/{log}");
    let page = host.get(&path);
    assert_eq!(page["place"], "elsewhere");
    host.tap(
        &format!("{path}/place"),
        &json!({"place":page["place"],"byItself":page["byItself"]}),
    );
    let opened = until_share(&shop, &host, &task, 50);
    assert_eq!(readings(&opened), ["clear"]);
    assert_eq!(shop.place.number("SELECT count(*) FROM runs"), Some(1));
    host.stop();
}

#[test]
fn the_next_flag_check_needs_no_tap_after_confirmation_or_return() {
    for confirm in [true, false] {
        let shop = Shop::new();
        let (at, hold) = Hold::at(&shop.place, "read for a flag");
        let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
        let task = shop.task(&host);
        let kind = links_a_flag_that_can_hang(&shop, &host, &task);
        let file = shop.place.data().join("artifact-types/slow-flag/main.py");
        let code = fs::read_to_string(&file).unwrap();
        let moved = shop.path("moved");
        let here = format!(
            r#"reading["place"] = "elsewhere" if os.path.exists({}) else path"#,
            json!(moved)
        );
        fs::write(file, code.replace(r#"reading["place"] = path"#, &here)).unwrap();
        agree(&host, kind);
        let flag = shop
            .place
            .rows(&format!("SELECT id FROM artifacts WHERE kind='{kind}'"));
        host.tap(&format!("/api/artifacts/{}/look", flag[0]), &json!({}));
        approve(&host, &task);
        shop.merged(&task);
        shop.passes(HOUR, 0.01);
        let first = until_share(&shop, &host, &task, 10);
        let flag = text(&first["artifactId"]);
        check_after_move(&shop, &host, &task, &hold, flag, &moved, confirm);
        until_share(&shop, &host, &task, 100);
        host.stop();
    }
}

#[test]
fn the_next_log_check_needs_no_tap_after_confirmation_or_return() {
    for confirm in [true, false] {
        let shop = Shop::new();
        let (kind, moved) = moving_log(&shop);
        let (at, hold) = Hold::at(&shop.place, "read for a flag");
        let host = shop.host_with(&[("ORCHARD_HOLD_AT", &at)]);
        plays(&shop, &[&says("clear", "Nothing is new.")]);
        let (task, log) = with_logs_from(&shop, &host, kind);
        lets_go(&host, &task, &log, true);
        host.tap(&format!("/api/tasks/{task}/approve"), &chosen(&host, &task));
        shop.merged(&task);
        shop.passes(HOUR, 0.01);
        until_share(&shop, &host, &task, 10);
        check_after_move(&shop, &host, &task, &hold, &log, &moved, confirm);
        let opened = until_share(&shop, &host, &task, 50);
        assert_eq!(readings(&opened), ["clear"]);
        host.stop();
    }
}

fn check_after_move(
    shop: &Shop,
    host: &Orchard,
    task: &str,
    hold: &Hold,
    id: &str,
    moved: &Path,
    confirm: bool,
) {
    let first = shop.now() + HOUR;
    shop.passes(HOUR, 0.01);
    let watched = after_flag_turn(shop, host, task, first);
    assert_eq!(watched["numbers"][0]["is"], "good");
    let path = format!("/api/artifacts/{id}");
    fs::write(moved, "").unwrap();
    let away = host.tap(&format!("{path}/look"), &json!({}));
    assert_eq!(away["place"], "elsewhere");
    let due = shop.now() + DAY;
    shop.passes(DAY + HOUR, 0.01);
    let blocked = after_flag_turn(shop, host, task, due);
    assert!(text(&blocked["now"]).contains("Confirm"), "{blocked}");
    hold.on();
    shop.passes(HOUR, 0.01);
    hold.until_there();
    if confirm {
        let page = host.get(&path);
        host.tap(
            &format!("{path}/place"),
            &json!({"place":page["place"],"byItself":page["byItself"]}),
        );
    } else {
        fs::remove_file(moved).unwrap();
        let back = host.tap(&format!("{path}/look"), &json!({}));
        assert_eq!(back["place"], away["placeBefore"]);
        assert!(back["placeBefore"].is_null());
    }
    let before = rollout(host, task);
    hold.go_on();
    assert_eq!(before["share"], "10%");
    assert!(before["asks"].is_null());
    assert_eq!(before["now"], "Orchard will check the flag again.");
}
