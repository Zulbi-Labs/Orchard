// Guards rights, leaves: only the owner gets in, and only from Orchard's page
// Runs with: rights
// In Orchard: no, A local port
//! Only the owner gets in, and only from Orchard's own page. Every case is a real request to a
//! real Host. What is behind the Host is a stand-in.
#![cfg(unix)]

mod host;
mod lasting;
#[path = "../crates/runner/tests/common/own_program.rs"]
mod own_program;
mod taps;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use host::{
    A_PANEL, Answer, Desk, LEAD, Owner, PAGE_KEY, PANEL, PICTURE, READER, Running, WORKER,
    read_answer, samples, with, written,
};
use lasting::lasting_folder;
use orchard_host::{
    Access, Files, Host, HostKey, Limits, Settings, own_name, routes,
    types::{Budget, Changed, LeadStatus},
};
use own_program::own;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
    net::{TcpListener, TcpStream},
    process::{Child, ChildStdout, Command},
    time::{Instant, sleep, timeout},
};

fn host() -> Running {
    Running::start(Limits::default())
}

const BUDGET: &str = "/api/accounts/a/budget";
const SET_BUDGET: &str = r#"{"requestId":"tap-1","budget":"no_limit","was":"left"}"#;

#[tokio::test]
async fn the_owner_signs_in_acts_and_signs_out() {
    let host = host();
    let nobody = host.ask("GET", "/api/session", &host.page(), "").await;
    assert_eq!(
        (nobody.status, nobody.body.as_str()),
        (200, r#"{"signedIn":false}"#)
    );
    assert_eq!(
        host.ask("GET", "/api/inbox", &host.page(), "")
            .await
            .refusal(),
        "signed_out"
    );

    let fresh = host.try_code(&host.door.new_code()).await;
    let signed = host.signed(&Owner::of(&fresh));
    let session = host.ask("GET", "/api/session", &signed, "").await.json();
    let began = fresh.json()["began"].as_i64().unwrap();
    let said = json!({ "signedIn": true, "owner": "Drew", "began": began });
    assert_eq!(session, said);
    let inbox = host.ask("GET", "/api/inbox", &signed, "").await;
    assert_eq!(
        (inbox.status, inbox.body.as_str()),
        (
            200,
            r#"{"items":[],"sorted":"blocking","lines":[],"asks":[],"leftRuns":0,"kinds":[],"leads":[],"proposals":[],"threads":[],"drafts":[],"paused":[]}"#
        )
    );
    let log = "/api/phases/p/log?after=7";
    assert_eq!(host.ask("GET", log, &signed, "").await.status, 200);
    let changed = host.ask("POST", BUDGET, &signed, SET_BUDGET).await;
    assert_eq!(
        (changed.status, &changed.json()["budget"]),
        (200, &json!("no_limit"))
    );
    assert_eq!(
        host.desk.done(),
        [
            "phase_log p LogPart { after: Some(7), before: None }",
            "Drew set_budget a tap-1"
        ]
    );

    let bye = host.ask("DELETE", "/api/session", &signed, "").await;
    assert_eq!((bye.status, bye.body.as_str()), (204, ""));
    assert!(bye.header("set-cookie").unwrap().contains("Max-Age=0"));
    for (method, path) in [
        ("GET", "/api/inbox"),
        ("POST", BUDGET),
        ("GET", "/api/events"),
    ] {
        assert_eq!(
            host.ask(method, path, &signed, SET_BUDGET).await.refusal(),
            "signed_out"
        );
    }
    assert_eq!(host.desk.done().len(), 2);
    // The answer to signing out can get lost. Whoever still has both halves hears what became of it.
    let session = host.ask("GET", "/api/session", &signed, "").await;
    let left = json!({ "signedIn": false, "left": true, "began": began });
    assert_eq!((session.status, session.json()), (200, left));
    for half in ["Cookie", PAGE_KEY] {
        let half = with(&signed, half, "");
        let session = host.ask("GET", "/api/session", &half, "").await;
        assert_eq!(session.body, nobody.body);
    }
}

#[tokio::test]
async fn the_cookie_and_every_answer_carry_their_protections() {
    let host = host();
    let answer = host.try_code(&host.door.new_code()).await;
    let cookie = answer.header("set-cookie").unwrap();
    let (pair, rest) = cookie.split_once("; ").unwrap();
    assert_eq!(rest, "HttpOnly; SameSite=Strict; Path=/");
    assert_eq!(pair.split_once('=').unwrap().1.len(), 64);
    let foreign = with(&host.page(), "Host", "evil.example");
    for answer in [
        answer,
        host.ask("GET", "/", &host.page(), "").await,
        host.ask("GET", "/api/inbox", &host.page(), "").await,
        host.ask("GET", "/", &foreign, "").await,
        host.ask("PUT", "/api/inbox", &host.page(), "").await,
        host.ask("GET", "/worker/tools", &[("Host", host.address())], "")
            .await,
    ] {
        let is = |name, value| assert_eq!(answer.header(name), Some(value), "{}", answer.head);
        is("cache-control", "no-store");
        is("cross-origin-resource-policy", "same-origin");
        is("x-content-type-options", "nosniff");
        is("referrer-policy", "no-referrer");
        let policy = answer.header("content-security-policy").unwrap();
        assert!(policy.starts_with("default-src 'none'; script-src 'self'; style-src 'self';"));
        assert!(policy.ends_with("frame-ancestors 'none'"));
        let panels = format!("; frame-src {}/panels/; ", own_name(host.port));
        assert!(policy.contains(&panels), "{policy}");
        assert!(!policy.contains("unsafe") && !policy.contains("http"));
        assert_eq!(answer.header("access-control-allow-origin"), None);
    }
}

/// The file of a stranger. What its frame can do in a real browser is tried in `web/tests/panel`.
#[tokio::test]
async fn a_panel_comes_closed_and_only_into_a_frame_of_the_page() {
    let host = host();
    let panel = format!("/panels/{PANEL}");
    // The frame has no key that it could show, and some browsers leave out the cookie too.
    let mut frame = host.page();
    frame.retain(|(name, _)| *name != PAGE_KEY && *name != "Origin");
    let ask = async |path: &str, headers: &[(&'static str, String)]| {
        host.ask("GET", path, headers, "").await
    };
    let dest = |place: &str| with(&frame, "Sec-Fetch-Dest", place);
    for headers in [frame.clone(), dest("iframe")] {
        let answer = ask(&panel, &headers).await;
        assert_eq!(answer.status, 200, "{}", answer.body);
        assert!(answer.body.starts_with("<!doctype html>") && answer.body.ends_with(A_PANEL));
        let is = |name, value| assert_eq!(answer.header(name), Some(value), "{}", answer.head);
        is("content-type", "text/html; charset=utf-8");
        is("connection-allowlist", "()");
        is("cache-control", "no-store");
        is("referrer-policy", "no-referrer");
        is("x-content-type-options", "nosniff");
        let policy = answer.header("content-security-policy").unwrap();
        let walls = "sandbox allow-scripts; default-src 'none'; script-src 'sha256-";
        assert!(policy.starts_with(walls), "{policy}");
        // The second one keeps out a script from elsewhere that names the hash of an own one.
        let end = "frame-ancestors 'self', script-src 'unsafe-inline'";
        assert!(policy.ends_with(end), "{policy}");
        // Orchard's own lines and the one script of the file.
        assert_eq!(policy.matches("'sha256-").count(), 2, "{policy}");
        assert!(
            !policy.contains("'self';") && !policy.contains("http"),
            "{policy}"
        );
    }
    let refused = |answer: host::Answer, status, word: &str| {
        assert_eq!((answer.status, answer.refusal().as_str()), (status, word));
        let policy = answer.header("content-security-policy").unwrap();
        assert!(policy.ends_with("frame-ancestors 'none'"), "{policy}");
    };
    refused(ask(&panel, &dest("document")).await, 403, "forbidden");
    refused(ask(&panel, &dest("empty")).await, 403, "forbidden");
    let foreign = with(&dest("iframe"), "Sec-Fetch-Site", "cross-site");
    refused(ask(&panel, &foreign).await, 403, "forbidden");
    for nowhere in ["/panels/a.b.d", "/panels/", "/panels", "/panels/a.b.c/d"] {
        refused(ask(nowhere, &dest("iframe")).await, 404, "not_found");
    }
    refused(
        host.ask("POST", &panel, &host.page(), "{}").await,
        405,
        "not_found",
    );
}

/// It comes from an agent. So a browser never takes it for more than its type says.
#[tokio::test]
async fn what_evidence_shows_comes_only_to_the_page_of_the_owner() {
    let host = host();
    let signed = host.signed(&host.sign_in().await);
    let answer = host.ask("GET", "/api/evidence/1", &signed, "").await;
    assert_eq!((answer.status, &*answer.body), (200, PICTURE));
    let is = |name, value| assert_eq!(answer.header(name), Some(value), "{}", answer.head);
    is("content-type", "image/png");
    is("content-disposition", "attachment");
    is("content-security-policy", "sandbox; default-src 'none'");
    is("x-content-type-options", "nosniff");
    is("cache-control", "no-store");
    is("cross-origin-resource-policy", "same-origin");
    // As a picture on another page would ask, and as one on this page would.
    let mut without_key = signed.clone();
    without_key.retain(|(name, _)| *name != PAGE_KEY);
    for nobody in [without_key, host.page()] {
        let answer = host.ask("GET", "/api/evidence/1", &nobody, "").await;
        assert_eq!(answer.status, 401, "{}", answer.body);
    }
    for nowhere in ["2", "x", "-1", "1/", "../1", "%2e%2e%2f1"] {
        let path = format!("/api/evidence/{nowhere}");
        let answer = host.ask("GET", &path, &signed, "").await;
        assert!([400, 404].contains(&answer.status), "{nowhere}");
        assert!(!answer.body.contains(PICTURE));
    }
}

#[tokio::test]
async fn a_code_works_once_and_only_the_newest_one() {
    let host = host();
    let (old, new) = (host.door.new_code(), host.door.new_code());
    assert_eq!(new.len(), 32);
    assert_eq!(host.try_code(&old).await.refusal(), "signed_out");
    // Two browsers race for one code.
    let (one, two) = tokio::join!(host.try_code(&new), host.try_code(&new));
    let mut statuses = [one.status, two.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 401]);
    assert_eq!(host.try_code(&new).await.status, 401);
}

#[tokio::test]
async fn wrong_codes_never_cost_the_owner_theirs() {
    let host = host();
    let wrong = host.door.wrong_codes();
    let code = host.door.new_code();
    for _ in 0..50 {
        assert_eq!(host.try_code("0").await.refusal(), "signed_out");
    }
    assert_eq!(*wrong.borrow(), 50);
    assert_eq!(host.try_code(&code).await.status, 200);
}

#[tokio::test]
async fn a_link_opened_while_signed_in_is_used_up_and_changes_nothing() {
    let host = host();
    let owner = host.sign_in().await;
    let signed = host.signed(&owner);
    let code = host.door.new_code();
    let body = json!({ "code": code }).to_string();
    let again = host.ask("POST", "/api/session", &signed, &body).await;
    assert_eq!((again.status, again.header("set-cookie")), (200, None));
    let again = again.json();
    let said = json!({ "signedIn": true, "owner": "Drew", "began": again["began"] });
    assert_eq!(again, said);
    let session = host.ask("GET", "/api/session", &signed, "").await;
    assert_eq!(session.json(), said, "it is still the same session");
    assert_eq!(host.try_code(&code).await.status, 401);
    assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);
}

/// Every local server at Orchard's name gets the cookie, and no server's program is bound to what a
/// browser lets a page do. Reads its cases from the router's own list, so a new route is covered.
#[tokio::test]
async fn the_cookie_alone_opens_nothing() {
    let host = host();
    let (owner, other) = (host.sign_in().await, host.sign_in().await);
    let nobody = host.ask("GET", "/api/session", &host.page(), "").await;
    let gone = host.sign_in().await;
    let leaves = host.signed(&gone);
    let bye = host.ask("DELETE", "/api/session", &leaves, "").await;
    assert_eq!(bye.status, 204);
    let signed = host.signed(&owner);
    let mut twice = signed.clone();
    twice.push((PAGE_KEY, owner.page_key.clone()));
    let with_key = |key: &str| {
        let half = Owner {
            cookie: owner.cookie.clone(),
            page_key: key.into(),
        };
        host.signed(&half)
    };
    let without = with(&signed, PAGE_KEY, "");
    let mut empty = without.clone();
    empty.push((PAGE_KEY, String::new()));
    let strangers = [
        ("no key", without),
        ("an empty one", empty),
        ("a very long one", with_key(&"0".repeat(4000))),
        ("a guess", with_key(&"0".repeat(64))),
        ("the one of another browser", with_key(&other.page_key)),
        ("the one of an ended session", with_key(&gone.page_key)),
        (
            "the cookie's own value",
            with_key(owner.cookie.split_once('=').unwrap().1),
        ),
        ("the right one twice", twice),
        ("the key without the cookie", with(&signed, "Cookie", "")),
        (
            "the cookie of an ended session with another key",
            host.signed(&Owner {
                cookie: gone.cookie.clone(),
                page_key: owner.page_key.clone(),
            }),
        ),
    ];
    let owned: Vec<_> = routes::<Desk>()
        .into_iter()
        .filter(|route| route.2 == Access::Owner)
        .collect();
    assert!(owned.len() > 30);
    for (what, headers) in &strangers {
        for (method, path, _) in &owned {
            let path = path.replace("{revision}", "1").replace("{id}", "x");
            let refused = host.ask(method.as_str(), &path, headers, "{}").await;
            let place = format!("{what}: {method} {path}");
            assert_eq!(
                (refused.status, refused.refusal().as_str()),
                (401, "signed_out"),
                "{place}"
            );
            assert_eq!(refused.header("set-cookie"), None, "{place}");
        }
        let session = host.ask("GET", "/api/session", headers, "").await;
        assert_eq!(
            (session.status, &session.body),
            (200, &nobody.body),
            "{what}"
        );
    }
    assert!(host.desk.done().is_empty());
    // Both browsers are still signed in, side by side.
    for owner in [&owner, &other] {
        let signed = host.signed(owner);
        assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);
    }
}

/// The key comes once. Whoever lost it, or the whole answer, signs in with another code.
#[tokio::test]
async fn a_page_without_its_key_gets_in_with_a_new_code() {
    let host = host();
    let lost = host.sign_in().await;
    let cookie_only = with(&host.page(), "Cookie", &lost.cookie);
    let code = host.door.new_code();
    let body = json!({ "code": code }).to_string();
    let answer = host.ask("POST", "/api/session", &cookie_only, &body).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    let cookie = answer.header("set-cookie").unwrap();
    let again = Owner {
        cookie: cookie.split(';').next().unwrap().into(),
        page_key: answer.json()["pageKey"].as_str().unwrap().into(),
    };
    assert_ne!(
        (&again.cookie, &again.page_key),
        (&lost.cookie, &lost.page_key)
    );
    let signed = host.signed(&again);
    assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);
}

#[tokio::test]
async fn a_ninth_browser_takes_the_place_of_the_first() {
    let host = host();
    let mut owners = vec![];
    for _ in 0..9 {
        owners.push(host.sign_in().await);
    }
    for (place, status) in [(0, 401), (1, 200), (8, 200)] {
        let signed = host.signed(&owners[place]);
        let answer = host.ask("GET", "/api/inbox", &signed, "").await;
        assert_eq!(answer.status, status, "{place}");
    }
}

#[tokio::test]
async fn a_page_from_before_the_key_is_told_to_load_again_and_keeps_its_code() {
    let host = host();
    let code = host.door.new_code();
    let body = json!({ "code": code }).to_string();
    let old = with(&host.page(), PAGE_KEY, "");
    let refused = host.ask("POST", "/api/session", &old, &body).await;
    assert_eq!((refused.status, refused.header("set-cookie")), (403, None));
    let said = refused.json()["message"].as_str().unwrap().to_owned();
    assert!(
        said.starts_with("This page is older than Orchard. Load it again"),
        "{said}"
    );
    assert_eq!(host.try_code(&code).await.status, 200);
}

#[tokio::test]
async fn strangers_cannot_keep_the_owner_or_a_worker_out() {
    let host = Running::start(Limits {
        strangers: 4,
        connections: 6,
        ..Limits::default()
    });
    let signed = host.signed(&host.sign_in().await);
    let bearer = format!("Bearer {WORKER}");
    let worker = [("Host", host.address()), ("Authorization", bearer)];
    let mut stream = Events::open(&host, &signed, None).await;
    // Someone opens many connections and never says anything.
    let mut silent = vec![];
    for _ in 0..40 {
        silent.push(host.connect().await);
    }
    let first = silent.remove(0);
    let closed = timeout(Duration::from_secs(5), read_answer_of_nobody(first)).await;
    assert_eq!(closed.expect("the oldest one stayed"), 0);
    assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);
    let tools = host.ask("GET", "/worker/tools", &worker, "");
    assert_eq!(tools.await.status, 200);
    // The owner's open page stayed through all of it.
    host.feed.changed(task("t1"));
    stream.until(r#""tasks":["t1"]"#).await;
}

async fn read_answer_of_nobody(mut stream: TcpStream) -> usize {
    stream.read(&mut [0; 16]).await.unwrap_or(0)
}

#[tokio::test]
async fn codes_and_sessions_run_out() {
    for seconds in [1, 2, 4, 8, 16] {
        if they_run_out_after(Duration::from_secs(seconds)).await {
            return;
        }
    }
    panic!("no code and no session worked, however long they live");
}

/// False if this computer was too slow to sign in and open the page within that time, which says
/// nothing about Orchard. A refusal before that time does.
async fn they_run_out_after(life: Duration) -> bool {
    let session_life = life + Duration::from_millis(500);
    let host = Running::start(Limits {
        code_life: life,
        session_life,
        heartbeat: Duration::from_millis(100),
        ..Limits::default()
    });
    let replaced = host.door.new_code();
    // Before the code and the session begin, so both end later than this says.
    let since = Instant::now();
    let too_slow_for = |life: Duration| {
        assert!(since.elapsed() >= life, "refused before its time");
        false
    };
    let entered = host.try_code(&host.door.new_code()).await;
    if entered.status == 401 {
        return too_slow_for(life);
    }
    assert_eq!(entered.status, 200, "{}", entered.body);
    let signed = host.signed(&Owner::of(&entered));
    let mut events = match Events::try_open(&host, &signed, None).await {
        Ok(events) => events,
        Err(head) => {
            assert!(head.contains(" 401 "), "{head}");
            return too_slow_for(session_life);
        }
    };
    let inbox = host.ask("GET", "/api/inbox", &signed, "").await;
    if inbox.status == 401 {
        return too_slow_for(session_life);
    }
    assert_eq!(inbox.status, 200, "{}", inbox.body);
    // Then at most a second and a half is left of the session, whatever its life.
    sleep(life - Duration::from_secs(1)).await;
    // First, because the next request with this session would clear it away.
    events.closes().await;
    let over = host.ask("GET", "/api/session", &signed, "").await;
    assert_eq!(over.body, r#"{"signedIn":false}"#, "nobody signed out");
    assert_eq!(host.try_code(&replaced).await.status, 401);
    assert_eq!(
        host.ask("GET", "/api/inbox", &signed, "").await.refusal(),
        "signed_out"
    );

    // That the owner signed out is known for no longer than the session would have lasted.
    let gone = host.signed(&host.sign_in().await);
    host.ask("DELETE", "/api/session", &gone, "").await;
    let left = host.ask("GET", "/api/session", &gone, "").await;
    assert_eq!(left.json()["left"], true);
    let code = host.door.new_code();
    sleep(life + Duration::from_millis(100)).await;
    assert_eq!(host.try_code(&code).await.status, 401);
    sleep(Duration::from_millis(500)).await;
    let left = host.ask("GET", "/api/session", &gone, "").await;
    assert_eq!(left.body, over.body);
    true
}

/// Only the last ones, or somebody who signs in and out for ever would fill the memory.
#[tokio::test]
async fn the_host_remembers_the_last_eight_that_the_owner_signed_out_of() {
    let host = host();
    // It begins before all the others, and ends after eight of them.
    let first = host.signed(&host.sign_in().await);
    let mut gone = vec![];
    for at in 0..10 {
        let signed = match at {
            8 => first.clone(),
            _ => host.signed(&host.sign_in().await),
        };
        host.ask("DELETE", "/api/session", &signed, "").await;
        gone.push(signed);
    }
    for (at, signed) in gone.iter().enumerate() {
        let session = host.ask("GET", "/api/session", signed, "").await;
        assert_eq!(session.json()["left"] == true, at > 1, "{at}");
    }
}

/// The page keeps the words for a demo apart from those for the real Orchard at the same address.
#[tokio::test]
async fn a_demo_says_that_the_owner_signed_out_of_a_demo() {
    let mut desk = Desk::default();
    desk.demo = true;
    let host = Running::start_at(0, Limits::default(), Path::new("/nowhere"), desk.into());
    let signed = host.signed(&host.sign_in().await);
    host.ask("DELETE", "/api/session", &signed, "").await;
    let left = host.ask("GET", "/api/session", &signed, "").await;
    let left = left.json();
    let said = json!({ "signedIn": false, "left": true, "demo": true, "began": left["began"] });
    assert_eq!(left, said);
    assert!(left["began"].is_i64());
}

/// A browser sends the cookie to every port of a name, so the owner's side has a name of its own.
#[tokio::test]
async fn each_side_answers_only_at_its_own_name() {
    let host = host();
    let signed = host.signed(&host.sign_in().await);
    let port = host.port;
    let own = format!("orchard.localhost:{port}");
    let with_token = |token: &str, name: &str| {
        let token = format!("Bearer {token}");
        vec![("Host", name.to_string()), ("Authorization", token)]
    };
    let bearer = |name: &str| with_token(WORKER, name);
    let reader = |name: &str| {
        with(
            &with_token(READER, name),
            "Content-Type",
            "application/json",
        )
    };
    let needs = "/reader/tools/what_needs_me";
    let ours = [
        format!("localhost:{port}"),
        format!("127.0.0.1:{port}"),
        format!("[::1]:{port}"),
    ];
    let foreign = [
        "evil.example".into(),
        format!("evil.example:{port}"),
        format!("127.0.0.1.evil.example:{port}"),
        format!("orchard.localhost.evil.example:{port}"),
        format!("other.orchard.localhost:{port}"),
        format!("other.localhost:{port}"),
        "orchard.localhost".into(),
        "127.0.0.1".into(),
        format!("orchard.localhost:{}", port ^ 1),
        format!("127.0.0.1:{}", port ^ 1),
        format!("127.1:{port}"),
        String::new(),
    ];
    for name in ours.iter().chain(&foreign) {
        let mut headers = with(&signed, "Host", name);
        for origin in [format!("http://{name}"), format!("http://{own}")] {
            headers = with(&headers, "Origin", &origin);
            for path in ["/api/session", "/api/inbox", "/api/events", "/api/nothing"] {
                let status = host.ask("GET", path, &headers, "").await.status;
                assert!([400, 403].contains(&status), "{name} {path} {status}");
            }
            for path in [BUDGET, "/api/session"] {
                let status = host.ask("POST", path, &headers, SET_BUDGET).await.status;
                assert!([400, 403].contains(&status), "{name} {path} {status}");
            }
        }
        if *name != host.address() {
            let answer = host.ask("GET", "/worker/tools", &bearer(name), "").await;
            assert!([400, 403].contains(&answer.status), "{name}");
            let answer = host.ask("POST", needs, &reader(name), "{}").await;
            assert!([400, 403].contains(&answer.status), "{name}");
        }
    }
    let at_own = host.ask("GET", "/worker/tools", &bearer(&own), "").await;
    assert_eq!(at_own.status, 403);
    let at_own = host.ask("POST", needs, &reader(&own), "{}").await;
    assert_eq!(at_own.status, 403);
    let mut twice = signed.clone();
    twice.push(("Host", "evil.example".into()));
    assert!([400, 403].contains(&host.ask("GET", "/api/inbox", &twice, "").await.status));
    let elsewhere = "http://evil.example/api/inbox";
    assert_eq!(host.ask("GET", elsewhere, &signed, "").await.status, 403);
    assert!(host.desk.done().is_empty());

    let worker = bearer(&host.address());
    let tools = host.ask("GET", "/worker/tools", &worker, "").await;
    assert_eq!(tools.status, 200);
    let read = host
        .ask("POST", needs, &reader(&host.address()), "{}")
        .await;
    assert_eq!(read.status, 200, "{}", read.body);
    assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);
}

#[tokio::test]
async fn someone_at_another_local_name_is_shown_the_right_one() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("index.html"), "the page").unwrap();
    let host = Running::start_at(0, Limits::default(), dir.path(), Arc::default());
    let port = host.port;
    let link = format!("http://orchard.localhost:{port}");
    for name in ["localhost", "127.0.0.1", "[::1]"] {
        for path in ["/", "/tasks/42"] {
            let headers = [("Host", format!("{name}:{port}"))];
            let answer = host.ask("GET", path, &headers, "").await;
            assert_eq!(answer.status, 404);
            assert!(
                answer
                    .header("content-type")
                    .unwrap()
                    .starts_with("text/html")
            );
            assert!(answer.body.contains(&link), "{}", answer.body);
            assert!(!answer.body.contains("the page"));
            assert_eq!(answer.header("set-cookie"), None);
        }
    }
    // As when a port that SSH forwards got another number.
    let other = port ^ 1;
    for name in ["orchard.localhost", "localhost", "127.0.0.1", "[::1]"] {
        let headers = [("Host", format!("{name}:{other}"))];
        let answer = host.ask("GET", "/", &headers, "").await;
        assert_eq!(answer.status, 403);
        let forward = format!("ssh -N -L {port}:127.0.0.1:{port} ");
        assert!(answer.body.contains(&forward), "{}", answer.body);
        assert!(!answer.body.contains("the page"));
        assert_eq!(answer.header("set-cookie"), None);
    }
    let headers = [("Host", format!("evil.example:{port}"))];
    let answer = host.ask("GET", "/", &headers, "").await;
    assert_eq!(
        (answer.status, answer.refusal().as_str()),
        (403, "forbidden")
    );
}

/// The browser adds the owner's cookie by itself, so each of these has to fail on its own.
#[tokio::test]
async fn another_page_cannot_change_or_read_anything() {
    let host = host();
    let owner = host.sign_in().await;
    let signed = host.signed(&owner);
    let changes = [
        ("Origin", ""),
        ("Origin", "null"),
        ("Origin", "http://evil.example"),
        ("Origin", "http://127.0.0.1:1"),
        ("Origin", &format!("https://{}", own_name(host.port))),
        // Pages of other local servers.
        ("Origin", &format!("http://{}", host.address())),
        ("Origin", &format!("http://localhost:{}", host.port)),
        ("Sec-Fetch-Site", ""),
        ("Sec-Fetch-Site", "cross-site"),
        ("Sec-Fetch-Site", "same-site"),
        ("Sec-Fetch-Site", "none"),
        ("Content-Type", ""),
        ("Content-Type", "text/plain"),
        ("Content-Type", "application/x-www-form-urlencoded"),
        ("Content-Type", "multipart/form-data; boundary=x"),
    ];
    for (name, value) in changes {
        let headers = with(&signed, name, value);
        for path in [BUDGET, "/api/projects"] {
            let refused = host.ask("POST", path, &headers, SET_BUDGET).await;
            let wanted = if name == "Content-Type" { 400 } else { 403 };
            assert_eq!(refused.status, wanted, "{name}: {value}");
            refused.refusal();
        }
        if name != "Content-Type" {
            let refused = host.ask("DELETE", "/api/session", &headers, "").await;
            assert_eq!(refused.status, 403, "{name}: {value}");
        }
        let code = host.door.new_code();
        let body = format!("{{\"code\":\"{code}\"}}");
        let refused = host.ask("POST", "/api/session", &headers, &body).await;
        assert!([400, 403].contains(&refused.status), "{name}: {value}");
        assert_eq!(refused.header("set-cookie"), None);
    }
    let reads = [
        ("Origin", "http://evil.example"),
        ("Origin", "null"),
        ("Sec-Fetch-Site", "cross-site"),
        ("Sec-Fetch-Site", "same-site"),
    ];
    for (name, value) in reads {
        for path in ["/api/session", "/api/inbox", "/api/events"] {
            let refused = host.ask("GET", path, &with(&signed, name, value), "").await;
            assert_eq!(
                (refused.status, refused.refusal().as_str()),
                (403, "forbidden")
            );
        }
    }
    // A page asks first before it sends such headers. No answer allows it.
    let foreign = with(&signed, "Origin", "http://evil.example");
    let ask = host.ask("OPTIONS", BUDGET, &foreign, "").await;
    assert!(ask.status >= 400 && ask.header("access-control-allow-origin").is_none());
    assert!(host.desk.done().is_empty());
    assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);
}

#[test]
fn the_routes_are_the_ones_in_the_contract() {
    let contract = include_str!("../web/src/api/types.ts");
    let mut promised: Vec<String> = contract
        .lines()
        .filter_map(|line| {
            let mut words = line.strip_prefix(" * ")?.split_whitespace();
            let (method, path) = (words.next()?, words.next()?);
            let path = path
                .split('?')
                .next()
                .filter(|path| path.starts_with("/api/"))?;
            Some(format!("{method} {path}"))
        })
        .collect();
    let owned = routes::<Desk>()
        .into_iter()
        .filter(|r| matches!(r.2, Access::Anyone | Access::Owner));
    let mut real: Vec<_> = owned
        .map(|(method, path, _)| format!("{method} {}", path.replace('{', ":").replace('}', "")))
        .collect();
    promised.sort_unstable();
    real.sort_unstable();
    assert!(promised.len() > 30, "{promised:?}");
    assert_eq!(real, promised);
}

/// Reads its cases from the router's own list, so a new route is covered from its first day.
#[tokio::test]
async fn no_credential_works_on_the_other_side() {
    let host = host();
    let owner = host.sign_in().await;
    let signed = host.signed(&owner);
    let all = routes::<Desk>();
    for programs in [Access::Worker, Access::Reader] {
        assert!(all.iter().any(|route| route.2 == programs));
    }
    let open = all.iter().filter(|route| route.2 == Access::Anyone);
    let open: Vec<_> = open
        .map(|(method, path, _)| format!("{method} {path}"))
        .collect();
    assert_eq!(open, ["GET /api/session", "POST /api/session"]);
    for (method, path, access) in all {
        let place = format!("{method} {path}");
        let path = path
            .replace("{revision}", "1")
            .replace("{tool}", "get_brief")
            .replace("{address}", PANEL)
            .replace("{file}", "1");
        let path = path.replace("{id}", "x") + "?of=c1&save=2";
        let ask = async |headers: &[(&'static str, String)]| {
            host.ask(method.as_str(), &path, headers, "{}").await
        };
        let refused = |answer: host::Answer, status, word| {
            assert_eq!(
                (answer.status, answer.refusal().as_str()),
                (status, word),
                "{place}"
            );
        };
        for (token, side) in [
            (WORKER, Access::Worker),
            (LEAD, Access::Worker),
            (READER, Access::Reader),
        ] {
            let bearer = ("Authorization", format!("Bearer {token}"));
            let alone = vec![("Host", host.address()), bearer.clone()];
            let with_page: Vec<_> = host.page().into_iter().chain([bearer.clone()]).collect();
            let with_owner: Vec<_> = signed.iter().cloned().chain([bearer]).collect();
            refused(ask(&with_page).await, 403, "forbidden");
            refused(ask(&with_owner).await, 403, "forbidden");
            match access {
                _ if access == side => {}
                Access::Worker | Access::Reader => {
                    refused(ask(&alone).await, 401, "signed_out");
                }
                Access::Owner | Access::Anyone | Access::Panel => {
                    refused(ask(&alone).await, 403, "forbidden");
                }
            }
        }
        let alone_with_cookie = vec![("Host", host.address()), ("Cookie", owner.cookie.clone())];
        // A worker's token in the place of the owner's.
        let name = owner.cookie.split_once('=').unwrap().0;
        let posing = with(&signed, "Cookie", &format!("{name}={WORKER}"));
        match access {
            Access::Worker | Access::Reader => {
                refused(ask(&signed).await, 403, "forbidden");
                refused(ask(&alone_with_cookie).await, 403, "forbidden");
                let nobody = vec![("Host", host.address())];
                refused(ask(&nobody).await, 401, "signed_out");
                let as_token = owner.cookie.split_once('=').unwrap().1;
                let bearer = ("Authorization", format!("Bearer {as_token}"));
                refused(ask(&[nobody[0].clone(), bearer]).await, 401, "signed_out");
            }
            Access::Owner => {
                refused(ask(&host.page()).await, 401, "signed_out");
                refused(ask(&posing).await, 401, "signed_out");
            }
            // Its address is the secret, and it shows nobody's work.
            Access::Anyone | Access::Panel => {}
        }
    }
    assert!(host.desk.done().is_empty(), "{:?}", host.desk.done());
}

/// What each route does behind the Host, as the stand-in notes it.
const DOES: &[(&str, &str)] = &[
    ("GET /api/inbox", ""),
    ("POST /api/inbox/sorted", "Drew sort_inbox Oldest 1"),
    ("POST /api/inbox/looked-at", "Drew look_at_answers r1 r2 1"),
    (
        "POST /api/projects/:id/priority",
        "Drew set_project_priority x 1",
    ),
    (
        "POST /api/initiatives/:id/priority",
        "Drew set_initiative_priority x 1",
    ),
    ("POST /api/tasks/:id/priority", "Drew set_task_priority x 1"),
    ("GET /api/projects", ""),
    ("GET /api/accounts", ""),
    ("GET /api/favorites", ""),
    ("POST /api/accounts/:id/favorite", "Drew set_favorite x 1"),
    ("GET /api/accounts/:id/models", "models x"),
    ("GET /api/step-plan", "step_plan c1"),
    ("GET /api/accounts/:id/left", "what_is_left x"),
    ("GET /api/packs", ""),
    ("GET /api/packs/:pack/skills/:skill", "skill_text x x"),
    ("GET /api/bundles", ""),
    ("GET /api/left-runs", ""),
    ("GET /api/workflow-copies", ""),
    ("POST /api/workflow-copies/:id", "Drew save_workflow x 1"),
    ("GET /api/workflow-uses", ""),
    ("POST /api/accounts/:id/starts", "Drew set_starts x 1"),
    ("POST /api/accounts/:id/at-limit", "Drew set_at_limit x 1"),
    ("POST /api/accounts/:id/keeps", "Drew set_keeps x 1"),
    ("POST /api/left-runs/:id/looked", "Drew looked x 1"),
    ("GET /api/kinds", ""),
    ("POST /api/kinds", "Drew bring_kind 1"),
    ("POST /api/kinds/:kind/take-out", "Drew take_out_kind x 1"),
    ("POST /api/kinds/:kind/agree", "Drew agree_to_kind x 1"),
    ("POST /api/kinds/:kind/take-back", "Drew take_back_kind x 1"),
    ("POST /api/kinds/:kind/people", "Drew choose_person x 1"),
    ("POST /api/kinds/:kind/override", "Drew set_override x 1"),
    (
        "POST /api/kinds/:kind/override/remove",
        "Drew remove_override x 1",
    ),
    (
        "POST /api/kinds/:kind/override/look",
        "Drew look_at_override x 1",
    ),
    ("POST /api/artifacts/:id/rule", "Drew look_at_rule x 1"),
    ("GET /api/artifacts", ""),
    ("GET /api/artifacts/find", "find_artifact c1"),
    ("GET /api/artifacts/would", "would_act c1 c1 c1 c1"),
    ("POST /api/artifacts", "Drew link_artifact 1"),
    ("GET /api/artifacts/:id", "artifact x"),
    ("GET /api/artifacts/:id/diff", "artifact_diff x c1 7"),
    ("POST /api/artifacts/:id/seen", "Drew see_news x 1"),
    ("POST /api/artifacts/:id/look", "Drew look_again x 1"),
    ("POST /api/artifacts/:id/place", "Drew confirm_place x 1"),
    (
        "POST /api/artifacts/:id/after-draft",
        "Drew yes_after_draft x 1",
    ),
    (
        "POST /api/tasks/:id/decide-changes",
        "{owner} decide_changes x 1",
    ),
    ("GET /api/artifacts/:id/review-merge", "merge_review x"),
    (
        "POST /api/artifacts/:id/confirm-merge",
        "{owner} confirm_merge x 1",
    ),
    (
        "POST /api/artifacts/:id/withdraw-merge",
        "{owner} withdraw_merge x 1",
    ),
    ("POST /api/artifacts/:id/hold", "{owner} hold_merge x 1"),
    ("POST /api/artifacts/:id/hold/end", "{owner} end_hold x 1"),
    ("POST /api/artifacts/:id/act", "Drew act x 1"),
    ("POST /api/links/earlier", "Drew allow_earlier 1"),
    ("POST /api/links/:id/access", "Drew set_task_access x 1"),
    ("POST /api/links/:id", "Drew change_link x 1"),
    ("POST /api/links/:id/unlink", "Drew unlink x 1"),
    ("POST /api/links/:id/news", "Drew handle_news x 1"),
    ("POST /api/actions/:id/decline", "Drew decline_action x 1"),
    ("POST /api/actions/:id/settle", "Drew settle_action x 1"),
    ("GET /api/needs-person", ""),
    (
        "GET /api/projects/:id/needs-person",
        "needs_person_in_project x",
    ),
    (
        "GET /api/initiatives/:id/needs-person",
        "needs_person_in_initiative x",
    ),
    ("GET /api/needs-person/:id/goes-on", "would_go_on x"),
    ("POST /api/needs-person", "{owner} keep_in_space 1"),
    ("POST /api/needs-person/end", "{owner} end_keep_in_space 1"),
    (
        "POST /api/projects/:id/needs-person",
        "{owner} keep_in_project x 1",
    ),
    (
        "POST /api/projects/:id/needs-person/end",
        "{owner} end_keep_in_project x 1",
    ),
    (
        "POST /api/initiatives/:id/needs-person",
        "{owner} keep_in_initiative x 1",
    ),
    (
        "POST /api/initiatives/:id/needs-person/end",
        "{owner} end_keep_in_initiative x 1",
    ),
    ("GET /api/readers", ""),
    ("POST /api/readers", "Drew allow_reader 1"),
    (
        "POST /api/readers/:id/take-back",
        "Drew take_back_reader x 1",
    ),
    ("GET /api/threads", ""),
    ("GET /api/threads/:id", "thread x"),
    (
        "GET /api/threads/:id/messages",
        "thread_talk x LogPart { after: None, before: Some(7) }",
    ),
    (
        "GET /api/threads/:id/log",
        "thread_log x LogPart { after: None, before: None }",
    ),
    ("GET /api/threads/:id/log/:n", "thread_step x 1"),
    ("POST /api/threads", "Drew start_thread 1"),
    ("POST /api/threads/:id/messages", "Drew write_in_thread x 1"),
    (
        "POST /api/threads/:id/messages/change",
        "Drew change_words_in_thread x 1",
    ),
    (
        "POST /api/threads/:id/messages/interrupt",
        "Drew interrupt_thread x 1",
    ),
    ("POST /api/threads/:id/stop", "Drew stop_thread x 1"),
    ("POST /api/threads/:id/seen", "Drew see_thread x 1"),
    ("POST /api/threads/:id/away", "Drew put_away x 1"),
    ("POST /api/readers/:id/drafts", "Drew let_draft x 1"),
    ("GET /api/drafts", ""),
    ("GET /api/drafts/:id", "draft x"),
    ("POST /api/drafts/:id/opened", "Drew opened_draft x 1"),
    (
        "POST /api/drafts/:id/throw-away",
        "Drew throw_away_draft x 1",
    ),
    ("GET /api/repository", "repository c1"),
    ("GET /api/folders", "folders Some(\"c1\")"),
    ("GET /api/new-folder", "new_folder c1"),
    ("POST /api/new-folder", "Drew create_folder 1"),
    ("POST /api/beginnings", "Drew begin_with_lead 1"),
    ("GET /api/projects/:id/tasks", "project_tasks x"),
    (
        "GET /api/projects/:id/lead/log",
        "lead_log x LogPart { after: None, before: None }",
    ),
    ("GET /api/projects/:id/lead/log/:n", "lead_step x 1"),
    ("GET /api/projects/:id/lead/notes", "lead_notes x"),
    (
        "GET /api/projects/:id/lead/messages",
        "lead_talk x LogPart { after: None, before: Some(7) }",
    ),
    ("GET /api/projects/:id/feedback", "feedback x"),
    ("GET /api/projects/:id/proposals", "proposals x"),
    ("GET /api/projects/:id/pause", "pausing x"),
    ("GET /api/accounts/:id/budget", "allowing x"),
    ("POST /api/projects/:id/pause", "Drew pause x 1"),
    ("POST /api/projects/:id/go-on", "Drew go_on x 1"),
    ("GET /api/projects/:id/archive", "archiving x"),
    ("GET /api/archived-projects", ""),
    ("POST /api/projects/:id/archive", "Drew archive_project x 1"),
    (
        "POST /api/projects/:id/bring-back",
        "Drew bring_project_back x 1",
    ),
    ("POST /api/projects/:id/delete", "Drew delete_project x 1"),
    ("POST /api/tasks/:id/go-on", "Drew choose_task x 1"),
    ("POST /api/tasks/:id/hold", "Drew hold_task x 1"),
    (
        "POST /api/projects/:id/proposals/accept",
        "Drew accept_proposal x 1",
    ),
    (
        "POST /api/projects/:id/proposals/decline",
        "Drew decline_proposal x 1",
    ),
    ("GET /api/tasks", ""),
    ("GET /api/tasks/:id", "task x"),
    ("GET /api/task-names/:id", "task_named x"),
    ("GET /api/tasks/:id/approval-plan", "approval_plan x"),
    ("GET /api/tasks/:id/waits", "could_wait x"),
    ("GET /api/tasks/:id/review-text", "review_text x"),
    ("GET /api/tasks/:id/pull-request", "pull_request x accepted"),
    ("GET /api/tasks/:id/design/:revision", "design_revision x 1"),
    ("GET /api/initiatives", ""),
    ("GET /api/initiatives/:id", "initiative x"),
    (
        "GET /api/news",
        "news LogPart { after: None, before: None }",
    ),
    (
        "GET /api/phases/:id/log",
        "phase_log x LogPart { after: None, before: None }",
    ),
    ("GET /api/phases/:id/log/:n", "phase_step x 1"),
    ("GET /api/phases/:id/changes", "changes x c1"),
    ("GET /api/phases/:id/newer-base", "newer_base x c1 7"),
    ("POST /api/projects", "Drew add_project 1"),
    ("GET /api/projects/:id/trials", "trials x"),
    ("GET /api/projects/:id/downloads", "downloads x"),
    ("GET /api/projects/:id/pull-request", "incoming x c1"),
    ("POST /api/projects/:id/name", "Drew rename_project x 1"),
    ("POST /api/projects/:id/settings", "Drew change_project x 1"),
    ("POST /api/projects/:id/identity", "Drew set_identity x 1"),
    ("POST /api/projects/:id/upstream", "Drew set_upstream x 1"),
    (
        "POST /api/projects/:id/how-to-try",
        "Drew set_how_to_try x 1",
    ),
    ("GET /api/projects/:id/accepts", "who_accepts x"),
    ("POST /api/projects/:id/accepts", "Drew set_accepts x 1"),
    (
        "POST /api/projects/:id/accepts/take-back",
        "Drew take_back_accepts x 1",
    ),
    ("GET /api/projects/:id/rules", "rules x"),
    ("POST /api/projects/:id/rules", "Drew set_rule x 1"),
    ("POST /api/projects/:id/rules/end", "Drew end_rules x 1"),
    ("GET /api/projects/:id/may-create", "may_create x"),
    (
        "POST /api/projects/:id/may-create",
        "Drew set_may_create x 1",
    ),
    ("POST /api/phases/:id/result/take", "Drew take_result x 1"),
    ("GET /api/previews", ""),
    ("GET /api/storage", ""),
    (
        "POST /api/storage/clear",
        "Drew clear_storage Downloads p1 1",
    ),
    ("POST /api/phases/:id/preview", "Drew start_preview x 1"),
    ("POST /api/previews/stop", "Drew stop_preview 1 1"),
    ("POST /api/projects/:id/trials", "Drew try_check x 1"),
    ("POST /api/projects/:id/trials/stop", "Drew stop_trial x 1"),
    ("POST /api/tasks/:id/checks", "Drew renew_checks x 1"),
    ("POST /api/projects/:id/tasks", "Drew add_task x 1"),
    ("POST /api/projects/:id/reviews", "Drew start_review x 1"),
    ("POST /api/projects/:id/agent", "Drew set_agent x 1"),
    ("POST /api/projects/:id/lead", "Drew set_lead x 1"),
    ("POST /api/projects/:id/lead/stop", "Drew stop_lead x 1"),
    (
        "POST /api/projects/:id/lead/refresh",
        "Drew refresh_lead x 1",
    ),
    (
        "POST /api/projects/:id/lead/messages",
        "Drew write_to_lead x 1",
    ),
    (
        "POST /api/projects/:id/lead/messages/change",
        "Drew change_words_to_lead x 1",
    ),
    (
        "POST /api/projects/:id/lead/messages/interrupt",
        "Drew interrupt_lead x 1",
    ),
    ("POST /api/tasks/:id/design", "Drew edit_design x 1"),
    ("POST /api/tasks/:id/accept-brief", "Drew accept_brief x 1"),
    ("POST /api/tasks/:id/approve", "Drew approve x 1"),
    ("POST /api/tasks/:id/rollouts", "Drew let_move x 1"),
    ("POST /api/tasks/:id/log-readers", "{owner} let_logs_go x 1"),
    ("POST /api/rollouts/:id", "Drew move_rollout x 1"),
    ("POST /api/rollouts/:id/end", "Drew end_flag x 1"),
    ("POST /api/phases/:id/start", "Drew start x 1"),
    ("POST /api/phases/:id/continue", "Drew resume x 1"),
    ("POST /api/phases/:id/stop", "Drew stop x 1"),
    ("POST /api/phases/:id/notes", "Drew add_note x 1"),
    ("POST /api/phases/:id/notes/change", "Drew change_note x 1"),
    (
        "POST /api/phases/:id/notes/interrupt",
        "Drew interrupt_phase x 1",
    ),
    ("POST /api/phases/:id/result", "Drew decide_result x 1"),
    ("POST /api/phases/:id/reopen", "Drew reopen x 1"),
    ("POST /api/phases/:id/branch", "Drew add_branch x 1"),
    ("POST /api/phases/:id/checks", "Drew run_checks x 1"),
    (
        "POST /api/projects/:id/initiatives",
        "Drew add_initiative x 1",
    ),
    ("POST /api/initiatives/:id", "Drew change_initiative x 1"),
    ("POST /api/initiatives/:id/complete", "Drew complete x 1"),
    (
        "POST /api/initiatives/:id/reopen",
        "Drew open_initiative x 1",
    ),
    (
        "POST /api/initiatives/:id/let-rules-act",
        "Drew let_rules_act_for_all x 1",
    ),
    ("POST /api/tasks/:id/initiative", "Drew move_task x 1"),
    ("POST /api/tasks/:id/waits", "Drew set_plan x 1"),
    ("POST /api/tasks/:id/points", "Drew say_point x 1"),
    ("POST /api/tasks/:id/drop", "Drew drop_task x 1"),
    ("POST /api/tasks/:id/take-up", "Drew take_up x 1"),
    (
        "POST /api/tasks/:id/let-rules-act",
        "Drew let_rules_act x 1",
    ),
    ("POST /api/tasks/:id/leave-out", "Drew leave_out x 1"),
    ("POST /api/tasks/:id/bring-back", "Drew bring_back x 1"),
    (
        "POST /api/tasks/:id/pull-request",
        "Drew send_pull_request x 1",
    ),
    (
        "POST /api/tasks/:id/pull-request/finish",
        "Drew finish_pull_request x 1",
    ),
    (
        "POST /api/tasks/:id/pull-request/leave",
        "Drew leave_pull_request x 1",
    ),
    ("POST /api/tasks/:id/wish/decline", "Drew decline_wish x 1"),
    (
        "POST /api/tasks/:id/wish/put-away",
        "Drew put_wish_away x 1",
    ),
    (
        "POST /api/tasks/:id/wish/let-rule-count",
        "Drew let_rule_count x 1",
    ),
    (
        "POST /api/tasks/:id/start-by-itself",
        "Drew start_by_itself x 1",
    ),
    ("POST /api/tasks/:id/ask-first", "Drew ask_first x 1"),
    ("GET /api/tasks/:id/may-draft", "may_draft x"),
    ("GET /api/projects/:id/may-draft", "may_draft_list x"),
    ("POST /api/tasks/:id/end-drafts", "Drew end_drafts x 1"),
    (taps::LEAVE_REPAIR, "Drew leave_repair x 1"),
    ("POST /api/phases/:id/ask-at-limit", "Drew ask_at_limit x 1"),
    ("POST /api/phases/:id/checks/stop", "Drew stop_check x 1"),
    ("POST /api/requests/:id/answer", "Drew answer x 1"),
    ("POST /api/requests/:id/take", "Drew take x 1"),
    ("POST /api/requests/:id/ask-lead", "Drew ask_lead x 1"),
    ("POST /api/accounts/:id/ask", "Drew ask_tool x 1"),
];

/// Each route of the contract, its whole address and what it says about it.
fn contract() -> Vec<(String, &'static str, &'static str)> {
    let contract = include_str!("../web/src/api/types.ts").lines();
    let lines = contract.filter_map(|line| line.strip_prefix(" * ")?.split_once(' '));
    lines
        .filter_map(|(method, rest)| {
            let (path, about) = rest.trim().split_once(' ')?;
            let route = format!("{method} {}", path.split('?').next()?);
            path.starts_with("/api/")
                .then_some((route, path, about.trim()))
        })
        .collect()
}

/// The body that the contract names for a route, such as `Start` or `{version}`.
fn body_of(route: &str, about: &str) -> String {
    let named = about.split('→').next().unwrap().trim();
    let body = if let Some(fields) = named.strip_prefix('{') {
        let all = json!({"generation": 1, "version": 1, "publication": 1, "text": "n",
            "outdates": "r1", "commit": "c1", "accountId": "codex", "resultId": "r1", "trialId": "1", "previewId": "1"});
        let fields = fields.trim_end_matches('}').split(", ");
        let mut body: Value = fields
            .map(|f| f.trim_end_matches('?'))
            .map(|f| (f.to_string(), all[f].clone()))
            .collect();
        body["requestId"] = "1".into();
        body
    } else if route.starts_with("POST") {
        samples::bodies()[named].clone()
    } else {
        return String::new();
    };
    body.to_string()
}

fn sample_of(answer: &str) -> Value {
    let one = match answer.trim_end_matches("[]") {
        "Inbox" => json!(samples::empty_inbox()),
        "AccessResult" => json!({"skipped":[]}),
        "Pausing" => json!(samples::pausing()),
        "Allowing" => json!(samples::allowing()),
        "Archiving" => json!(samples::archiving()),
        "ArchivedProject" => json!(samples::archived_project()),
        "Storage" => json!(samples::storage()),
        "RunsNow" => json!(samples::runs_now(Some("t-1"))),
        "Project" => json!(samples::project(None)),
        "Folders" => json!(samples::folders(None)),
        "NewFolder" => json!(orchard_host::types::NewFolder {
            path: "/home/owner/garden".into()
        }),
        "Begun" => json!(orchard_host::types::Begun {
            project_id: "p-1".into(),
            initiative_id: None,
        }),
        "Repository" => json!(samples::repository(Some("main"))),
        "TaskSummary" => json!(samples::summary()),
        "Task" => json!(samples::full_task()),
        "InitiativeSummary" => json!(samples::an_initiative()),
        "Initiative" => json!(samples::initiative()),
        "NewsLine" => json!(samples::news()),
        "Proposal" => json!(samples::proposal(orchard_host::types::ProposalState::Open)),
        "LeadMessage" => json!(samples::lead_message(None)),
        "DesignRevision" => json!(samples::revision()),
        "LogLine" => json!(samples::log()[0]),
        "AgentStep" => json!(samples::a_step()),
        "Changes" => json!(samples::changes()),
        "WouldBring" => json!(samples::would_bring()),
        "CouldWait" => json!(samples::could_wait()),
        "ReviewText" => json!(samples::review_text()),
        "PullRequest" => json!(samples::pull_request()),
        "HelpRequest" => json!(samples::request()),
        "Account" => json!(samples::an_account()),
        "Models" => json!(samples::models()),
        "ApprovalPlan" => json!(samples::approval_plan()),
        "StepPlan" => json!(samples::step_plan()),
        "Favorite" => json!(samples::favorite()),
        "WhatIsLeft" => json!(samples::what_is_left()),
        "ToolAnswer" => json!(samples::tool_answer()),
        "Pack" => json!(samples::pack()),
        "SkillText" => json!(samples::skill_text()),
        "Bundles" => json!(samples::bundles()),
        "LeftRun" => json!(samples::left_run()),
        "WorkflowCopy" => json!(samples::workflow_copy()),
        "WorkflowUse" => json!(samples::workflow_use()),
        "Kinds" => json!(samples::kinds()),
        "Found" => json!(samples::found()),
        "WouldAct" => json!(samples::would_act()),
        "ArtifactSummary" => {
            json!(samples::artifact_summary(
                orchard_host::types::ArtifactState::Known
            ))
        }
        "Artifact" => json!(samples::artifact()),
        "ArtifactDiff" => json!(samples::artifact_diff()),
        "ChangeDecisions" => json!(samples::change_decisions()),
        "MergeReview" => json!(samples::merge_review()),
        "ArtifactAction" => {
            json!(samples::artifact_action(
                orchard_host::types::ActionState::Did
            ))
        }
        "RuleLook" => json!(samples::rule_look()),
        "OverrideLook" => json!(samples::override_look()),
        "Reader" => json!(samples::reader()),
        "NeedsPerson" => json!(samples::needs_person(
            orchard_host::types::KeptAction::Start
        )),
        "WouldGoOn" => json!(samples::would_go_on()),
        "Thread" => json!(samples::thread(orchard_host::types::LeadStatus::Idle)),
        "ThreadMessage" => json!(samples::thread_message(None)),
        "Draft" => json!(samples::draft()),
        "Feedback" => json!(samples::feedback()),
        "Downloads" => json!(samples::downloads()),
        "Incoming" => json!(samples::incoming()),
        "WhoAccepts" => json!(samples::who_accepts(orchard_host::types::OnlyByTap::Plan)),
        "Rules" => json!(samples::rules()),
        "MayCreate" => json!(samples::may_create()),
        "MayDraft" => json!(samples::may_draft()),
        "FoundTask" => json!(orchard_host::types::FoundTask {
            task_id: "t1".into()
        }),
        "Trial" => json!(samples::trial(orchard_host::types::CheckState::Pass)),
        "Preview" => json!(samples::preview(orchard_host::types::PreviewState::Open)),
        other => panic!("no sample of {other}"),
    };
    if answer.ends_with("[]") {
        json!([one])
    } else {
        one
    }
}

/// The same requests as above with the right credential and what the contract asks for. So a
/// refusal there came from the guard and not from something broken.
#[tokio::test]
async fn every_route_does_its_own_work_for_the_owner() {
    let host = host();
    *host.desk.lead.lock().unwrap() = Some(samples::lead(LeadStatus::Idle));
    let signed = host.signed(&host.sign_in().await);
    let session = host.ask("GET", "/api/session", &signed, "").await.json();
    let name = session["owner"].as_str().unwrap();
    let mut tried = vec![];
    for (route, path, about) in contract() {
        let method = route.split(' ').next().unwrap();
        // These have cases of their own.
        if about.ends_with("Session")
            || ["/api/events", "/api/evidence/:id"].contains(&path)
            || route == "POST /api/accounts/:id/budget"
        {
            continue;
        }
        let (path, about) = (
            path.replace(":id", "x")
                .replace(":kind", "x")
                .replace(":revision", "1")
                .replace("/log/:n", "/log/1")
                .replace(":pack", "x")
                .replace(":skill", "x")
                .replace("=x", "=c1")
                .replace("=n", "=7"),
            about,
        );
        let answers = about.split('→').next_back().unwrap().split([' ', ',']);
        let wanted = answers.into_iter().find(|word| !word.is_empty()).unwrap();
        let before = host.desk.done().len();
        let body = body_of(&route, about);
        let answer = host.ask(method, &path, &signed, &body).await;
        assert_eq!(answer.status, 200, "{route}: {}", answer.body);
        if !route.ends_with("/lead") {
            assert_eq!(answer.json(), sample_of(wanted), "{route}");
        }
        let does = DOES
            .iter()
            .find(|(name, _)| *name == route)
            .expect(&route)
            .1;
        assert_eq!(
            host.desk.done()[before..].join(","),
            does.replace("{owner}", name),
            "{route}"
        );
        tried.push(route);
    }
    assert_eq!(tried.len(), DOES.len(), "{tried:?}");
}

/// Whoever adds a tap has to say what it is compared with. Whether that is true is for the case
/// `every_tap_is_for_the_screen_it_was_made_on` in `what-is-told.rs`.
#[test]
fn every_tap_says_what_it_is_compared_with() {
    let bodies: BTreeMap<String, BTreeSet<String>> = contract()
        .into_iter()
        .filter(|(route, ..)| route.starts_with("POST"))
        .map(|(route, _, about)| (route.clone(), body_of(&route, about)))
        .map(|(route, body)| (route, serde_json::from_str::<Value>(&body).unwrap()))
        .map(|(route, body)| (route, body.as_object().unwrap().keys().cloned().collect()))
        .collect();
    let real = routes::<Desk>().into_iter();
    let real = real.filter(|(method, _, access)| *method == "POST" && *access == Access::Owner);
    let mut real: BTreeSet<_> = real
        .map(|(method, path, _)| format!("{method} {}", path.replace('{', ":").replace('}', "")))
        .collect();
    for tap in taps::table() {
        let route = tap.route;
        assert!(real.remove(&route), "{route} is no tap, or is there twice");
        // Making an initiative rests on nothing that is on screen, and asking a tool changes nothing.
        let alone = [
            // The owner chooses both name and path. Creation refuses an occupied folder.
            "POST /api/new-folder",
            "POST /api/projects/:id/initiatives",
            "POST /api/accounts/:id/ask",
            // One more tool may read, or this one may not any more. Nothing else can change under it.
            "POST /api/readers",
            "POST /api/readers/:id/take-back",
            // It starts and decides nothing, and an old page cannot take back what a newer one said.
            "POST /api/threads/:id/seen",
            // It gives no right, and an update waits beside what is in force.
            "POST /api/kinds",
            // The person or the artifact is named by the ID that its source gave it, and a second time
            // changes nothing.
            "POST /api/kinds/:kind/people",
            // It keeps nothing, and what it shows is compared once the owner says yes to it.
            "POST /api/kinds/:kind/override/look",
            // The same as for a thread, and a look changes nothing outside.
            "POST /api/artifacts/:id/seen",
            "POST /api/artifacts/:id/look",
            // Nobody can change a draft or an unsure action, and the store refuses one that is over.
            "POST /api/actions/:id/decline",
            "POST /api/actions/:id/settle",
            // One piece of news never changes, and one that is not there any more is refused.
            "POST /api/links/:id/news",
            // Nobody has to see a right to end it.
            "POST /api/projects/:id/rules/end",
            // It is about one draft, which nobody can change.
            "POST /api/drafts/:id/opened",
            "POST /api/drafts/:id/throw-away",
            // It says what the owner wants, starts nothing and gives no right.
            "POST /api/accounts/:id/favorite",
            // Neither decides anything about the work, and an answer that was looked at stays so.
            "POST /api/inbox/sorted",
            "POST /api/inbox/looked-at",
            // It only takes away, so it counts from an old page too.
            "POST /api/artifacts/:id/hold",
            "POST /api/needs-person",
            "POST /api/projects/:id/needs-person",
            "POST /api/initiatives/:id/needs-person",
        ];
        assert_eq!(tap.compared.is_empty(), alone.contains(&&*route), "{route}");
        let named = tap.compared.iter().chain(&tap.own).cloned();
        let named: BTreeSet<_> = named.chain(["requestId".to_owned()]).collect();
        assert_eq!(named, bodies[&route], "{route}");
    }
    let table = "Add these to the table in docs/decisions/005-join.md";
    assert!(real.is_empty(), "{table}: {real:?}");
}

/// Two tabs are open. The older one must not undo what the newer one chose.
#[tokio::test]
async fn a_setting_from_an_old_tab_is_refused() {
    let host = host();
    let signed = host.signed(&host.sign_in().await);
    let set = async |path: &str, body: Value| {
        let answer = host.ask("POST", path, &signed, &body.to_string()).await;
        (
            answer.status,
            answer.json()["error"].as_str().unwrap_or("").to_string(),
        )
    };
    let done = (200, String::new());
    let old = (409, "outdated".to_string());
    let budget = |to: &str, was: &str| json!({"requestId": "1", "budget": to, "was": was});
    assert_eq!(set(BUDGET, budget("no_limit", "left")).await, done);
    assert_eq!(set(BUDGET, budget("not_set", "left")).await, old);
    assert_eq!(set(BUDGET, budget("not_set", "no_limit")).await, done);

    let lead = "/api/projects/x/lead";
    let shown = |account: &str, itself: bool| json!({"accountId": account, "startsItself": itself});
    let choose = |to: Option<Value>, was: Option<Value>| {
        let mut body = to.unwrap_or(json!({"startsItself": false}));
        body["requestId"] = "1".into();
        if let Some(was) = was {
            body["was"] = was;
        }
        body
    };
    let (a, b) = (shown("a", true), shown("b", true));
    assert_eq!(
        set(lead, choose(Some(a.clone()), Some(b.clone()))).await,
        old
    );
    assert_eq!(set(lead, choose(Some(a.clone()), None)).await, done);
    for was in [None, Some(b.clone()), Some(shown("a", false))] {
        assert_eq!(set(lead, choose(Some(b.clone()), was)).await, old);
    }
    assert_eq!(set(lead, choose(None, Some(b))).await, old);
    assert_eq!(set(lead, choose(None, Some(a))).await, done);
}

#[tokio::test]
async fn unknown_addresses_and_methods_are_refused_plainly() {
    let host = host();
    let owner = host.sign_in().await;
    let signed = host.signed(&owner);
    for (method, path) in [
        ("GET", "/api"),
        ("GET", "/api/nothing"),
        ("GET", "/api/../api/nothing"),
        ("PUT", "/api/inbox"),
        ("POST", "/api/inbox"),
        ("DELETE", "/worker/tools"),
        ("GET", "/worker/nothing"),
        ("GET", "/reader/tools"),
        ("POST", "/"),
    ] {
        let worker = [("Host", host.address())];
        let headers = if path.starts_with("/worker") || path.starts_with("/reader") {
            &worker[..]
        } else {
            &signed
        };
        let answer = host.ask(method, path, headers, "{}").await;
        assert_eq!(answer.refusal(), "not_found", "{method} {path}");
    }
    for path in [
        "/api/tasks/x/design/none",
        "/api/phases/x/log?after=x",
        "/api/phases/x/changes",
        "/api/phases/x/newer-base?of=c1",
        "/api/tasks/%ff",
    ] {
        let answer = host.ask("GET", path, &signed, "").await;
        assert_eq!(
            (answer.status, answer.refusal().as_str()),
            (400, "invalid"),
            "{path}"
        );
    }
    for body in [
        "",
        "{",
        "[]",
        "{}",
        r#"{"requestId":"1","budget":"no_limit"}"#,
        r#"{"requestId":"","budget":"no_limit","was":"left"}"#,
        r#"{"requestId":"a b","budget":"no_limit","was":"left"}"#,
        r#"{"requestId":"1","budget":"left","was":"left"}"#,
        r#"{"requestId":"1","budget":"no_limit","was":"left","owner":"Someone"}"#,
    ] {
        let answer = host.ask("POST", BUDGET, &signed, body).await;
        assert_eq!(
            (answer.status, answer.refusal().as_str()),
            (400, "invalid"),
            "{body}"
        );
    }
    assert!(host.desk.done().is_empty());
}

/// Another program had this port while Orchard was off. An error would keep its script in place.
#[tokio::test]
async fn a_service_worker_that_somebody_left_here_is_told_to_go() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("index.html"), "the page").unwrap();
    fs::write(dir.path().join("sw.js"), "Orchard's own").unwrap();
    let host = Running::start_at(0, Limits::default(), dir.path(), Arc::default());
    let own = vec![("Host", own_name(host.port))];
    let script = with(&own, "Service-Worker", "script");
    for path in [
        "/theirs.js",
        "/",
        "/deep/theirs",
        "/api/theirs.js",
        "/worker/theirs.js",
        "/sw.js?theirs",
    ] {
        let answer = host.ask("GET", path, &script, "").await;
        assert_eq!(answer.status, 200, "{path}");
        assert!(
            answer
                .header("content-type")
                .unwrap()
                .starts_with("text/javascript"),
            "{path}"
        );
        assert!(answer.body.contains("registration.unregister()"), "{path}");
        assert_eq!(answer.header("service-worker-allowed"), Some("/"), "{path}");
        let change = host.ask("POST", path, &script, "{}").await;
        assert!(!change.body.contains("unregister"), "{path}");
        let asked_plainly = host.ask("GET", path, &own, "").await;
        assert!(!asked_plainly.body.contains("unregister"), "{path}");
    }
    let ours = host.ask("GET", "/sw.js", &script, "").await;
    assert_eq!((ours.status, ours.body.as_str()), (200, "Orchard's own"));
    let elsewhere = with(&script, "Host", "evil.example");
    assert_eq!(
        host.ask("GET", "/theirs.js", &elsewhere, "").await.status,
        403
    );
}

#[cfg_attr(on_a_mac_too, doc = "Links on its disk")]
#[tokio::test]
async fn no_address_reaches_a_file_outside_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("dist");
    fs::create_dir_all(web.join("assets")).unwrap();
    fs::write(web.join("index.html"), "the page").unwrap();
    fs::write(web.join("assets/app.js"), "the script").unwrap();
    fs::write(dir.path().join("secret.txt"), "private").unwrap();
    std::os::unix::fs::symlink(dir.path().join("secret.txt"), web.join("link.txt")).unwrap();
    std::os::unix::fs::symlink(dir.path(), web.join("up")).unwrap();
    let host = Running::start_at(0, Limits::default(), &web, Arc::default());
    let own = [("Host", own_name(host.port))];
    let get = async |path| host.ask("GET", path, &own, "").await;

    let script = get("/assets/app.js").await;
    assert_eq!((script.status, script.body.as_str()), (200, "the script"));
    assert_eq!(
        script.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    for path in ["/", "/tasks/42", "/?x=1", "/index.html"] {
        let page = get(path).await;
        assert_eq!(
            (page.status, page.body.as_str()),
            (200, "the page"),
            "{path}"
        );
    }
    for path in [
        "/../secret.txt",
        "/assets/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/..%2fsecret.txt",
        "/%2e%2e%2fsecret%2etxt",
        "/..\\secret.txt",
        "/%2e%2e",
        "//etc/passwd.txt",
        "/link.txt",
        "/up/secret.txt",
        "/assets/missing.js",
        "/index.html%00.js",
    ] {
        let answer = get(path).await;
        assert!(!answer.body.contains("private"), "{path}");
        assert_eq!(
            (answer.status, answer.refusal().as_str()),
            (404, "not_found"),
            "{path}"
        );
    }
}

#[tokio::test]
async fn large_and_slow_requests_are_cut_off() {
    let host = Running::start(Limits {
        body_bytes: 1000,
        receive_time: Duration::from_secs(60),
        ..Limits::default()
    });
    let owner = host.sign_in().await;
    let signed = host.signed(&owner);
    let large = format!("{{\"requestId\":\"{}\"}}", "x".repeat(1000));
    let answer = host.ask("POST", BUDGET, &signed, &large).await;
    assert_eq!((answer.status, answer.refusal().as_str()), (413, "invalid"));

    // No length is given, so only counting can notice it.
    let mut chunks = host.connect().await;
    let endless = head_of(&signed, "Transfer-Encoding: chunked\r\n\r\n") + "64\r\n";
    let _ = chunks.write_all(endless.as_bytes()).await;
    for _ in 0..30 {
        let chunk = "x".repeat(100) + "\r\n64\r\n";
        if chunks.write_all(chunk.as_bytes()).await.is_err() {
            break;
        }
    }
    assert_eq!(read_answer(&mut chunks).await.status, 413);

    assert!(host.desk.done().is_empty());
    assert_eq!(host.ask("GET", "/api/inbox", &signed, "").await.status, 200);

    // Below the usual ten seconds, so that a Host with only those is noticed.
    for seconds in 1..=5 {
        if slow_ones_are_cut_off_after(Duration::from_secs(seconds)).await {
            return;
        }
    }
    panic!("a slow request is cut off too late, or without an answer");
}

/// The beginning of a change, up to `rest`.
fn head_of(headers: &[(&'static str, String)], rest: &str) -> String {
    let mut head = format!("POST {BUDGET} HTTP/1.1\r\nConnection: close\r\n");
    for (name, value) in headers {
        head += &format!("{name}: {value}\r\n");
    }
    head + rest
}

/// False if a cut came late, or if this computer was too slow for what had to arrive within that
/// time. Whatever it sent in time gets its answer, however slow either side is after that.
async fn slow_ones_are_cut_off_after(time: Duration) -> bool {
    let host = Running::start(Limits {
        receive_time: time,
        ..Limits::default()
    });
    // The answer, and whether the request was there in time.
    let ask = async |request: String| {
        let since = Instant::now();
        let mut stream = host.connect().await;
        let _ = stream.write_all(request.as_bytes()).await;
        let in_time = since.elapsed() < time / 2;
        (read_answer(&mut stream).await, in_time)
    };
    let is_cut_off = |answer: &Answer| [0, 408].contains(&answer.status);
    let code = format!("{{\"code\":\"{}\"}}", host.door.new_code());
    let (entered, in_time) = ask(written("POST", "/api/session", &host.page(), &code)).await;
    if is_cut_off(&entered) && !in_time {
        return false;
    }
    assert_eq!(entered.status, 200, "{entered:?}");
    let signed = host.signed(&Owner::of(&entered));
    for (rest, told) in [("Content-Length: 50\r\n\r\n{", true), ("X-Slow: ", false)] {
        let since = Instant::now();
        let (answer, in_time) = ask(head_of(&signed, rest)).await;
        assert!(is_cut_off(&answer), "{answer:?}");
        if told && answer.status == 0 {
            assert!(!in_time, "it was cut off without a word");
            return false;
        }
        if since.elapsed() >= Duration::from_secs(8) {
            return false;
        }
    }
    assert!(host.desk.done().is_empty());
    let (after, in_time) = ask(written("GET", "/api/inbox", &signed, "")).await;
    if is_cut_off(&after) && !in_time {
        return false;
    }
    assert_eq!(after.status, 200, "{after:?}");
    true
}

/// An open event stream.
struct Events {
    stream: TcpStream,
    text: String,
}

impl Events {
    async fn open(
        host: &Running,
        headers: &[(&'static str, String)],
        cursor: Option<&str>,
    ) -> Self {
        let events = Self::try_open(host, headers, cursor).await;
        events.unwrap_or_else(|head| panic!("{head}"))
    }

    /// Or how the refusal begins.
    async fn try_open(
        host: &Running,
        headers: &[(&'static str, String)],
        cursor: Option<&str>,
    ) -> Result<Self, String> {
        let mut request = "GET /api/events HTTP/1.1\r\nConnection: close\r\n".to_string();
        for (name, value) in headers {
            request += &format!("{name}: {value}\r\n");
        }
        if let Some(cursor) = cursor {
            request += &format!("Last-Event-ID: {cursor}\r\n");
        }
        let mut stream = host.connect().await;
        stream
            .write_all((request + "\r\n").as_bytes())
            .await
            .unwrap();
        let mut events = Self {
            stream,
            text: String::new(),
        };
        let head = events.until("\r\n\r\n").await;
        match head.contains("200 OK") && head.contains("text/event-stream") {
            true => Ok(events),
            false => Err(head),
        }
    }

    async fn until(&mut self, end: &str) -> String {
        loop {
            if let Some(at) = self.text.find(end) {
                let rest = self.text.split_off(at + end.len());
                return std::mem::replace(&mut self.text, rest);
            }
            let mut bytes = [0; 4096];
            let read = timeout(Duration::from_secs(10), self.stream.read(&mut bytes)).await;
            let read = read.expect("nothing arrived").unwrap();
            assert_ne!(read, 0, "the stream ended after {:?}", self.text);
            self.text += std::str::from_utf8(&bytes[..read]).unwrap();
        }
    }

    /// The next event as its cursor and its data. Heartbeats are skipped.
    async fn next(&mut self) -> (String, String) {
        loop {
            let piece = self.until("\n\n").await;
            if let Some(id) = piece.lines().find_map(|line| line.strip_prefix("id: ")) {
                let data = piece.lines().find_map(|line| line.strip_prefix("data: "));
                return (id.into(), data.unwrap().into());
            }
        }
    }

    async fn closes(&mut self) {
        let mut rest = vec![];
        let end = timeout(Duration::from_secs(5), self.stream.read_to_end(&mut rest)).await;
        end.expect("the stream stayed open").unwrap();
    }
}

fn task(id: &str) -> Changed {
    Changed {
        tasks: vec![id.into()],
        ..Changed::default()
    }
}

const EVERYTHING: &str = r#"{"tasks":[],"projects":[],"threads":[],"artifacts":[]}"#;

#[tokio::test]
async fn a_page_follows_changes_and_resumes_where_it_was() {
    let host = host();
    let signed = host.signed(&host.sign_in().await);
    let mut events = Events::open(&host, &signed, None).await;
    let (start, first) = events.next().await;
    assert_eq!(first, EVERYTHING);
    host.feed.changed(task("a"));
    let (cursor, data) = events.next().await;
    assert_eq!(
        data,
        r#"{"tasks":["a"],"projects":[],"threads":[],"artifacts":[]}"#
    );
    drop(events);

    host.feed.changed(task("b"));
    host.feed.changed(task("c"));
    let mut events = Events::open(&host, &signed, Some(&cursor)).await;
    assert_eq!(
        events.next().await.1,
        r#"{"tasks":["b","c"],"projects":[],"threads":[],"artifacts":[]}"#
    );
    let mut events = Events::open(&host, &signed, Some(&start)).await;
    assert_eq!(
        events.next().await.1,
        r#"{"tasks":["a","b","c"],"projects":[],"threads":[],"artifacts":[]}"#
    );
    // From before a restart, or made up.
    let other = Running::start(Limits::default());
    let signed = other.signed(&other.sign_in().await);
    let mut events = Events::open(&other, &signed, Some(&cursor)).await;
    assert_eq!(events.next().await.1, EVERYTHING);
}

#[tokio::test]
async fn event_streams_are_limited_beat_and_end_with_the_session() {
    let host = Running::start(Limits {
        event_streams: 2,
        heartbeat: Duration::from_millis(100),
        ..Limits::default()
    });
    let owner = host.sign_in().await;
    let signed = host.signed(&owner);
    let mut one = Events::open(&host, &signed, None).await;
    let two = Events::open(&host, &signed, None).await;
    let third = host.ask("GET", "/api/events", &signed, "").await;
    assert_eq!((third.status, third.refusal().as_str()), (429, "blocked"));

    // A page that is gone gives its place back.
    drop(two);
    let deadline = Instant::now() + Duration::from_secs(5);
    while host.ask("HEAD", "/api/events", &signed, "").await.status == 429 {
        assert!(Instant::now() < deadline);
        sleep(Duration::from_millis(50)).await;
    }
    one.next().await;
    one.until("event: ping\ndata: {}\n\n").await;
    one.until("event: ping\ndata: {}\n\n").await;

    let other = host.signed(&host.sign_in().await);
    host.ask("DELETE", "/api/session", &signed, "").await;
    one.closes().await;
    assert_eq!(host.ask("GET", "/api/inbox", &other, "").await.status, 200);
}

/// `orchard serve` as a real process.
struct Serve {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Serve {
    fn start(data: &Path, more: &[&str]) -> Self {
        let mut child = Command::new(own(env!("CARGO_BIN_EXE_orchard")))
            .args(["serve", "--port", "0", "--data"])
            .arg(data)
            .args(more)
            // The program asks every agent tool it finds whether it is signed in. A test must
            // not find the owner's.
            .env("PATH", "/usr/bin:/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        Self {
            lines: BufReader::new(child.stdout.take().unwrap()).lines(),
            child,
        }
    }

    async fn line_with(&mut self, part: &str) -> String {
        loop {
            let line = timeout(Duration::from_secs(20), self.lines.next_line()).await;
            let line = line.expect("no output").unwrap().expect("it ended");
            if line.contains(part) {
                return line;
            }
        }
    }

    /// Where it runs and the code in the link.
    async fn link(&mut self) -> (u16, String) {
        let line = self.line_with("Sign in: http://orchard.localhost:").await;
        let (address, code) = line.split_once("/#code=").unwrap();
        (
            address.rsplit_once(':').unwrap().1.parse().unwrap(),
            code.into(),
        )
    }

    async fn refused(self) -> String {
        self.refused_with(1).await
    }

    async fn refused_with(mut self, code: i32) -> String {
        let status = timeout(Duration::from_secs(20), self.child.wait()).await;
        assert_eq!(status.expect("it runs").unwrap().code(), Some(code));
        let mut errors = String::new();
        let mut stderr = self.child.stderr.take().unwrap();
        stderr.read_to_string(&mut errors).await.unwrap();
        errors
    }
}

async fn sign_in_at(port: u16, code: &str) -> u16 {
    let body = format!("{{\"code\":\"{code}\"}}");
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!(
        "POST /api/session HTTP/1.1\r\nHost: orchard.localhost:{port}\r\n\
         Origin: http://orchard.localhost:{port}\r\nSec-Fetch-Site: same-origin\r\nContent-Type: application/json\r\n\
         X-Orchard-Page-Key: \r\nConnection: close\
         \r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    read_answer(&mut stream).await.status
}

#[cfg_attr(on_a_mac_too, doc = "A lock says whether a Host runs")]
#[tokio::test]
async fn the_program_shows_links_only_where_it_may_and_keeps_no_code() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("orchard");
    let mut serve = Serve::start(&data, &["--print-link"]);
    let (port, first) = serve.link().await;
    assert_eq!(first.len(), 32);
    serve
        .child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"\n")
        .await
        .unwrap();
    let (_, second) = serve.link().await;
    assert_ne!(first, second);
    for _ in 0..5 {
        assert_eq!(sign_in_at(port, &first).await, 401);
    }
    serve.line_with("5 wrong sign-in codes").await;
    assert_eq!(sign_in_at(port, &second).await, 200);
    let (mut folders, mut files) = (vec![data.clone()], 0);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            files += 1;
            let bytes = fs::read(&path).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            let kept = text.contains(&first) || text.contains(&second);
            assert!(!kept, "{} has a code", path.display());
        }
    }
    assert!(files > 2, "the database and the key are there");

    let another = Serve::start(&data, &["--print-link"]).refused().await;
    assert!(
        another.contains("Another Orchard already runs"),
        "{another}"
    );
    serve.child.kill().await.unwrap();

    let mut quiet = Serve::start(&data, &[]);
    quiet.line_with("It keeps its data in").await;
    let mut stderr = BufReader::new(quiet.child.stderr.take().unwrap()).lines();
    let why = timeout(Duration::from_secs(5), stderr.next_line()).await;
    let why = why.expect("it does not explain itself").unwrap().unwrap();
    assert!(why.contains("--print-link"), "{why}");
    quiet
        .child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"\n\n")
        .await
        .unwrap();
    let more = timeout(Duration::from_millis(500), quiet.lines.next_line()).await;
    assert!(more.is_err(), "{more:?}");
}

/// The sandbox of a worker of another Orchard can leave temporary folders open.
#[cfg_attr(on_a_mac_too, doc = "Rights of files, and other temporary folders")]
#[tokio::test]
async fn a_code_that_somebody_leaves_in_a_temporary_folder_lets_nobody_in() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("orchard");
    let mut serve = Serve::start(&data, &[]);
    let line = serve.line_with("Orchard runs at").await;
    let port = line.rsplit_once(':').unwrap().1.parse().unwrap();
    let mut stderr = BufReader::new(serve.child.stderr.take().unwrap()).lines();
    let why = stderr.next_line().await.unwrap().unwrap();
    assert!(why.contains("temporary folder"), "{why}");
    let private = data.join("private");
    assert!(!private.join("serving").exists());
    // As `orchard link` would leave it, with a value of its own for the Host.
    let end = SystemTime::now() + Duration::from_secs(300);
    let end = end.duration_since(UNIX_EPOCH).unwrap().as_secs();
    let hash = Sha256::digest(b"planted code");
    let hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    let id = serve.child.id().unwrap();
    for (name, word) in [
        ("serving", format!("{id} {port} planted\n")),
        ("link", format!("{hash} {end}\n")),
    ] {
        fs::write(private.join(name), word).unwrap();
        fs::set_permissions(private.join(name), fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert_eq!(sign_in_at(port, "code").await, 401);
}

/// As for a service, which has no terminal.
#[cfg_attr(on_a_mac_too, doc = "A lock says whether a Host runs")]
#[tokio::test]
async fn another_terminal_gets_a_link_to_the_orchard_that_runs() {
    // Not a temporary folder, because there it gives no links. The name needs quotes.
    let dir = lasting_folder("it's ");
    let data = dir.path().join("orchard");
    let link = |more: &[&str]| {
        let mut command = std::process::Command::new(own(env!("CARGO_BIN_EXE_orchard")));
        command.args(["link", "--data"]).arg(&data).args(more);
        let ended = command.env("PATH", "/usr/bin:/bin").output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        let (out, errors) = (text(ended.stdout), text(ended.stderr));
        assert_eq!(ended.status.success(), errors.is_empty(), "{errors}");
        let code = out
            .split_once("/#code=")
            .map(|(_, rest)| rest[..32].to_owned());
        code.ok_or(errors)
    };
    let why = link(&["--print-link"]).unwrap_err();
    assert!(why.contains("No Orchard runs with"), "{why}");

    let mut serve = Serve::start(&data, &[]);
    let line = serve.line_with("Orchard runs at").await;
    let port = line.rsplit_once(':').unwrap().1.parse().unwrap();
    serve.line_with("It keeps its data in").await;
    let mut stderr = BufReader::new(serve.child.stderr.take().unwrap()).lines();
    let how = stderr.next_line().await.unwrap().unwrap();
    let how = how.split_once("in a terminal: ").unwrap().1;
    let mut shell = std::process::Command::new("/bin/sh");
    let ended = shell.args(["-c", &format!("{how} --print-link")]).output();
    let ended = ended.unwrap();
    assert!(ended.status.success(), "{ended:?}");

    let why = link(&[]).unwrap_err();
    assert!(why.contains("not a terminal"), "{why}");
    let first = link(&["--print-link"]).unwrap();
    let second = link(&["--print-link"]).unwrap();
    assert_eq!(sign_in_at(port, &first).await, 401);
    assert_eq!(sign_in_at(port, &second).await, 200);
    assert_eq!(sign_in_at(port, &second).await, 401);

    // Another program can have the port once this Host is gone, and with it a link that somebody
    // opens then. The next Host on the same port does not know that code.
    let lost = link(&["--print-link"]).unwrap();
    // Nothing of it comes out of the Host itself.
    serve.child.kill().await.unwrap();
    while let Some(line) = serve.lines.next_line().await.unwrap() {
        assert!(!line.contains("code="), "{line}");
    }
    let why = link(&["--print-link"]).unwrap_err();
    assert!(why.contains("No Orchard runs with"), "{why}");
    let mut next = Serve::start(&data, &["--port", &port.to_string()]);
    next.line_with("It keeps its data in").await;
    assert!(!data.join("private/link").exists());
    assert_eq!(sign_in_at(port, &lost).await, 401);
    let mut stderr = BufReader::new(next.child.stderr.take().unwrap()).lines();
    stderr.next_line().await.unwrap();
    let good = link(&["--print-link"]).unwrap();
    assert_eq!(sign_in_at(port, &good).await, 200);

    // One that stops takes everything back before another program can have its port. A request that
    // is not finished keeps it alive after that.
    link(&["--print-link"]).unwrap();
    let mut half = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let head = format!(
        "POST /api/session HTTP/1.1\r\nHost: orchard.localhost:{port}\r\n\
         Origin: http://orchard.localhost:{port}\r\nSec-Fetch-Site: same-origin\r\n\
         Content-Type: application/json\r\nX-Orchard-Page-Key: \r\nContent-Length: 12\r\n\r\n"
    );
    half.write_all(head.as_bytes()).await.unwrap();
    // It has the head by the time it has answered another request.
    assert_eq!(sign_in_at(port, "wrong").await, 401);
    let id = next.child.id().unwrap().to_string();
    let told = std::process::Command::new("/bin/kill").arg(id).status();
    assert!(told.unwrap().success());
    while TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
        sleep(Duration::from_millis(5)).await;
    }
    for name in ["link", "serving"] {
        assert!(!data.join("private").join(name).exists(), "{name}");
    }
    half.write_all(br#"{"code":"x"}"#).await.unwrap();
    assert_eq!(read_answer(&mut half).await.status, 401, "it still ran");
    assert!(next.child.wait().await.unwrap().success());

    // What a killed one left is gone before the next one takes its port, here in vain.
    fs::write(data.join("private/serving"), "1 1 x\n").unwrap();
    let taken = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    Serve::start(&data, &["--port", &port]).refused().await;
    assert!(!data.join("private/serving").exists());
}

/// These belong to pages that an agent wrote, and such a page can stay in the browser for its port.
#[tokio::test]
async fn orchard_never_starts_where_a_result_is_tried() {
    let dir = lasting_folder("");
    let data = dir.path().join("orchard");
    for port in ["21800", "21899"] {
        let why = Serve::start(&data, &["--port", port]).refused_with(2).await;
        assert!(why.contains("not a port Orchard can use"), "{why}");
    }
}

/// A link for another terminal is not worth an Orchard that ends after its work began.
#[tokio::test]
async fn an_orchard_that_cannot_give_links_says_so_and_runs() {
    let dir = lasting_folder("");
    let data = dir.path().join("orchard");
    let mut first = Serve::start(&data, &[]);
    // It has written everything there by the time it says this.
    let mut stderr = BufReader::new(first.child.stderr.take().unwrap()).lines();
    stderr.next_line().await.unwrap();
    first.child.kill().await.unwrap();
    // Nobody writes a file with this name now.
    fs::create_dir(data.join("private/serving.new")).unwrap();
    let mut serve = Serve::start(&data, &["--print-link"]);
    let (port, code) = serve.link().await;
    let mut stderr = BufReader::new(serve.child.stderr.take().unwrap()).lines();
    let why = stderr.next_line().await.unwrap().unwrap();
    assert!(why.contains("`orchard link` does not work"), "{why}");
    assert_eq!(sign_in_at(port, &code).await, 200);
}

#[test]
fn the_program_says_how_to_use_it_and_which_one_it_is() {
    let said = |args: &[&str]| {
        let ended = std::process::Command::new(own(env!("CARGO_BIN_EXE_orchard")))
            .args(args)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        (
            ended.status.code(),
            String::from_utf8(ended.stdout).unwrap(),
            String::from_utf8(ended.stderr).unwrap(),
        )
    };
    for args in [
        &["--help"][..],
        &["-h"],
        &["help"],
        &["serve", "--help"],
        &["serve", "-h"],
        &["mcp", "--help"],
    ] {
        let (code, out, errors) = said(args);
        assert_eq!((code, errors.as_str()), (Some(0), ""), "{args:?}");
        assert!(out.contains("orchard serve") && out.contains("--data"));
    }
    let (code, out, _) = said(&["--version"]);
    assert_eq!(code, Some(0));
    assert_eq!(out, format!("orchard {}\n", env!("CARGO_PKG_VERSION")));

    // A mistake is still a mistake.
    let (code, out, errors) = said(&["serve", "--hlep"]);
    assert_ne!(code, Some(0));
    assert!(out.is_empty() && errors.contains("--hlep"));
}

/// A service from before still has them. If it started without a word, the owner would count on something that
/// does nothing.
#[test]
fn what_was_only_for_plugins_is_refused_before_anything_is_there() {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("orchard");
    for flag in ["--runner", "--room-proxy"] {
        let ended = std::process::Command::new(own(env!("CARGO_BIN_EXE_orchard")))
            .args([
                "serve",
                "--data",
                data.to_str().unwrap(),
                flag,
                "/some/plugin",
            ])
            .output()
            .unwrap();
        assert_eq!(ended.status.code(), Some(2));
        let said = String::from_utf8(ended.stderr).unwrap();
        let why = format!("{flag} was for plugins, and Orchard starts agents only by itself now.");
        assert!(said.contains(&why), "{said}");
        assert!(!data.exists());
    }
}

/// A service writes this into a log, at each restart.
#[test]
fn a_password_in_the_wrong_place_is_not_repeated() {
    let proxy = "http://q7user:q7word@proxy.example:3128";
    let joined = format!("--room-proxy={proxy}");
    let glued = format!("--room-proxy{proxy}");
    let account = format!("--proxy={proxy}");
    let data = tempfile::tempdir().unwrap();
    let data = data.path().to_str().unwrap();
    for (args, says) in [
        (
            &["serve", "--data", data, &joined][..],
            "Orchard does not know --room-proxy. A value follows its flag after a space",
        ),
        (
            &["serve", "--data", data, &glued],
            "does not know --room-proxyhttp.",
        ),
        (
            &["serve", "--data", data, proxy],
            "There is a word too much.",
        ),
        (
            &["serve", "--data", data, "--room-proxy", proxy],
            "--room-proxy was for plugins",
        ),
        (&["link", &joined], "Orchard does not know --room-proxy."),
        (&["account", "add", &account], "in a terminal"),
    ] {
        let ended = std::process::Command::new(own(env!("CARGO_BIN_EXE_orchard")))
            .args(args)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        assert!(!ended.status.success());
        let all = [ended.stdout, ended.stderr].concat();
        let all = String::from_utf8(all).unwrap();
        assert!(all.contains(says), "{args:?}: {all}");
        assert!(!all.contains("q7"), "{all}");
    }
}

#[cfg_attr(on_a_mac_too, doc = "Rights of files, and other temporary folders")]
#[tokio::test]
async fn the_program_refuses_a_data_folder_that_is_not_private() {
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();
    let open = Serve::start(dir.path(), &["--print-link"]).refused().await;
    assert!(open.contains("Other people on this computer"), "{open}");
    let repository = tempfile::tempdir().unwrap();
    fs::create_dir(repository.path().join(".git")).unwrap();
    let here = repository.path().join("no-data-here");
    let inside = Serve::start(&here, &["--print-link"]).refused().await;
    assert!(inside.contains("inside the repository"), "{inside}");
    assert!(!here.exists());
}

fn settings(port: u16) -> Settings {
    Settings {
        port,
        owner: "Drew".into(),
        files: Files::read(Path::new("/nowhere")).unwrap(),
        limits: Limits::default(),
        key: HostKey::new(),
        demo: false,
    }
}

/// A browser may use either address for Orchard's name, so neither may belong to someone else.
#[cfg_attr(on_a_mac_too, doc = "Two addresses for one port")]
#[tokio::test]
async fn the_host_has_both_local_addresses_or_does_not_start() {
    let host = host();
    for address in ["127.0.0.1", "::1"] {
        let mut stream = TcpStream::connect((address, host.port)).await.unwrap();
        let request = format!(
            "GET /api/session HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            own_name(host.port)
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        assert_eq!(read_answer(&mut stream).await.status, 200, "{address}");
    }
    for address in ["127.0.0.1", "::1"] {
        let other = TcpListener::bind((address, 0)).await.unwrap();
        let port = other.local_addr().unwrap().port();
        let bound = Host::bind(settings(port), Arc::<Desk>::default()).await;
        let error = bound.err().expect("it started").to_string();
        assert!(
            error.contains(address) && error.contains("--port"),
            "{error}"
        );
    }
}

async fn until_a_change_arrives(desk: &Desk) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while desk.calls.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline, "no change arrived");
        sleep(Duration::from_millis(10)).await;
    }
}

fn budget_request(signed: &[(&str, String)], body: &str) -> String {
    let mut request = format!("POST {BUDGET} HTTP/1.1\r\n");
    for (name, value) in signed {
        request += &format!("{name}: {value}\r\n");
    }
    request += &format!("Content-Length: {}\r\n\r\n{body}", body.len());
    request
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_ends_streams_and_finishes_changes() {
    let mut host = host();
    *host.desk.slow.lock().unwrap() = Duration::from_millis(700);
    // Both wait at the same time, so each has to fit whichever of them happens first.
    *host.desk.budget.lock().unwrap() = Some(Budget::NoLimit);
    let changes = ["tap-1", "tap-2"]
        .map(|tap| format!(r#"{{"requestId":"{tap}","budget":"no_limit","was":"no_limit"}}"#));
    let signed = host.signed(&host.sign_in().await);
    let mut events = Events::open(&host, &signed, None).await;
    let mut idle = host.connect().await;
    let request = budget_request(&signed, &changes[0]);
    let mut change = host.connect().await;
    change.write_all(request.as_bytes()).await.unwrap();
    until_a_change_arrives(&host.desk).await;
    // The client of this one leaves, and its change still counts.
    let mut left = host.connect().await;
    left.write_all(budget_request(&signed, &changes[1]).as_bytes())
        .await
        .unwrap();
    while host.desk.calls.lock().unwrap().len() < 2 {
        sleep(Duration::from_millis(5)).await;
    }
    drop(left);

    host.tell_to_stop();
    events.closes().await;
    let answer = read_answer(&mut change).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(read_answer(&mut idle).await.status, 0);
    assert!(host.stopped());
    let mut done = host.desk.done();
    done.sort_unstable();
    assert_eq!(done, ["Drew set_budget a tap-1", "Drew set_budget a tap-2"]);
    for address in ["127.0.0.1", "::1"] {
        let late = TcpStream::connect((address, host.port)).await;
        assert!(late.is_err(), "{address} still listens");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stopping_does_not_wait_forever() {
    let mut host = Running::start(Limits {
        last_changes: Duration::from_millis(300),
        ..Limits::default()
    });
    *host.desk.slow.lock().unwrap() = Duration::from_secs(60);
    let signed = host.signed(&host.sign_in().await);
    let mut change = host.connect().await;
    let request = budget_request(&signed, SET_BUDGET);
    change.write_all(request.as_bytes()).await.unwrap();
    until_a_change_arrives(&host.desk).await;
    let since = Instant::now();
    host.tell_to_stop();
    assert!(!host.stopped());
    assert!(since.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn the_program_stops_when_it_is_told_to() {
    let dir = tempfile::tempdir().unwrap();
    for signal in ["INT", "TERM"] {
        // The folder is free again each time.
        let mut serve = Serve::start(&dir.path().join("orchard"), &["--print-link"]);
        serve.link().await;
        let id = serve.child.id().unwrap().to_string();
        let sent = Command::new("kill").args(["-s", signal, &id]).status();
        assert!(sent.await.unwrap().success());
        let status = timeout(Duration::from_secs(10), serve.child.wait()).await;
        assert_eq!(
            status.expect("it runs on").unwrap().code(),
            Some(0),
            "{signal}"
        );
    }
}
