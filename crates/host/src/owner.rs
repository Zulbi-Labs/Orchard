use std::convert::Infallible;

use axum::{
    Extension, Json,
    body::Body,
    extract::{Path, Query, State},
    handler::Handler,
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::stream;
use serde::Deserialize;
use tokio::{
    sync::{OwnedSemaphorePermit, watch},
    time::{Interval, MissedTickBehavior, interval},
};

use crate::{
    Feed,
    desk::{LogPart, OwnerDesk, Reply},
    door::Visitor,
    guard::{Sent, cookie_name, left},
    panel,
    server::{Access, App, Route},
    types::*,
};

type Host<D> = State<App<D>>;
type Given = Path<String>;

fn read<D: OwnerDesk, H: Handler<T, App<D>>, T: 'static>(path: &'static str, on: H) -> Route<D> {
    Route::new(Access::Owner, Method::GET, path, on)
}

fn change<D: OwnerDesk, H: Handler<T, App<D>>, T: 'static>(path: &'static str, on: H) -> Route<D> {
    Route::new(Access::Owner, Method::POST, path, on)
}

/// A change of one thing: its ID is in the path and the rest in the body.
macro_rules! tap {
    ($path:literal, $operation:ident) => {
        change(
            $path,
            async |State(app): Host<D>,
                   Path(id): Given,
                   Extension(by): Extension<Visitor>,
                   Sent(body)| {
                app.desk.$operation(&by.owner, &id, body).await.map(Json)
            },
        )
    };
}

/// A read of everything of one kind, or of one thing by its ID.
macro_rules! show {
    ($path:literal, $operation:ident) => {
        read($path, async |State(app): Host<D>| {
            app.desk.$operation().await.map(Json)
        })
    };
    ($path:literal, $operation:ident, id) => {
        read($path, async |State(app): Host<D>, Path(id): Given| {
            app.desk.$operation(&id).await.map(Json)
        })
    };
}

#[derive(Deserialize)]
struct Comparison {
    link: String,
    reading: i64,
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

#[derive(Deserialize)]
struct Switches {
    #[serde(default)]
    off: String,
    choices: Option<String>,
}

#[derive(Deserialize)]
struct Accepting {
    result: Option<String>,
    change: Option<String>,
}

#[derive(Deserialize)]
struct Would {
    task: String,
    kind: String,
    theirs: String,
    #[serde(default)]
    place: String,
}

#[derive(Deserialize)]
struct Edits {
    of: String,
    since: Option<String>,
}

#[derive(Deserialize)]
struct Newer {
    of: String,
    save: i64,
}

#[derive(Deserialize)]
struct Link {
    link: String,
}

#[derive(Deserialize)]
struct Folder {
    folder: String,
}

#[derive(Deserialize)]
struct Around {
    at: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

async fn a_panel<D: OwnerDesk>(State(app): Host<D>, Path(address): Given) -> Reply<Response> {
    Ok(panel::closed(&app.desk.panel(&address).await?))
}

/// Never as anything that a browser would run, also if somebody opened the address itself.
async fn an_evidence_file<D: OwnerDesk>(
    State(app): State<App<D>>,
    Path(file): Path<i64>,
) -> Reply<Response> {
    let shown = app.desk.evidence_file(file).await?;
    let headers = [
        (header::CONTENT_TYPE, shown.media_type),
        (header::CONTENT_DISPOSITION, "attachment"),
        (
            header::CONTENT_SECURITY_POLICY,
            "sandbox; default-src 'none'",
        ),
    ];
    Ok((headers, shown.bytes).into_response())
}

pub(crate) fn routes<D: OwnerDesk>() -> Vec<Route<D>> {
    vec![
        Route::new(Access::Anyone, Method::GET, "/api/session", who),
        Route::new(Access::Anyone, Method::POST, "/api/session", sign_in),
        Route::new(Access::Owner, Method::DELETE, "/api/session", sign_out),
        read("/api/events", events),
        Route::new(Access::Panel, Method::GET, "/panels/{address}", a_panel),
        read("/api/evidence/{id}", an_evidence_file),
        show!("/api/inbox", inbox),
        change(
            "/api/inbox/sorted",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(sort)| {
                app.desk.sort_inbox(&by.owner, sort).await.map(Json)
            },
        ),
        change(
            "/api/inbox/looked-at",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(looked)| {
                app.desk.look_at_answers(&by.owner, looked).await.map(Json)
            },
        ),
        show!("/api/kinds", kinds),
        change(
            "/api/kinds",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(new)| {
                app.desk.bring_kind(&by.owner, new).await.map(Json)
            },
        ),
        tap!("/api/kinds/{kind}/take-out", take_out_kind),
        tap!("/api/kinds/{kind}/agree", agree_to_kind),
        tap!("/api/kinds/{kind}/take-back", take_back_kind),
        tap!("/api/kinds/{kind}/people", choose_person),
        tap!("/api/kinds/{kind}/override", set_override),
        tap!("/api/kinds/{kind}/override/remove", remove_override),
        tap!("/api/artifacts/{id}/rule", look_at_rule),
        tap!("/api/kinds/{kind}/override/look", look_at_override),
        show!("/api/artifacts", artifacts),
        read(
            "/api/artifacts/find",
            async |State(app): Host<D>, Query(Text { text }): Query<Text>| {
                app.desk.find_artifact(&text).await.map(Json)
            },
        ),
        read(
            "/api/artifacts/would",
            async |State(app): Host<D>, Query(of): Query<Would>| {
                let would = (app.desk).would_act(&of.task, &of.kind, &of.theirs, &of.place);
                would.await.map(Json)
            },
        ),
        show!("/api/artifacts/{id}", artifact, id),
        read(
            "/api/artifacts/{id}/diff",
            async |State(app): Host<D>, Path(id): Given, Query(q): Query<Comparison>| {
                app.desk
                    .artifact_diff(&id, &q.link, q.reading)
                    .await
                    .map(Json)
            },
        ),
        change(
            "/api/artifacts",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(new)| {
                app.desk.link_artifact(&by.owner, new).await.map(Json)
            },
        ),
        tap!("/api/artifacts/{id}/seen", see_news),
        tap!("/api/artifacts/{id}/look", look_again),
        tap!("/api/artifacts/{id}/place", confirm_place),
        tap!("/api/artifacts/{id}/after-draft", yes_after_draft),
        show!("/api/artifacts/{id}/review-merge", merge_review, id),
        tap!("/api/tasks/{id}/decide-changes", decide_changes),
        tap!("/api/artifacts/{id}/confirm-merge", confirm_merge),
        tap!("/api/artifacts/{id}/withdraw-merge", withdraw_merge),
        tap!("/api/artifacts/{id}/hold", hold_merge),
        tap!("/api/artifacts/{id}/hold/end", end_hold),
        tap!("/api/artifacts/{id}/act", act),
        tap!("/api/actions/{id}/decline", decline_action),
        tap!("/api/actions/{id}/settle", settle_action),
        tap!("/api/tasks/{id}/rollouts", let_move),
        tap!("/api/tasks/{id}/log-readers", let_logs_go),
        tap!("/api/rollouts/{id}", move_rollout),
        tap!("/api/rollouts/{id}/end", end_flag),
        tap!("/api/links/{id}", change_link),
        change(
            "/api/links/earlier",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(new)| {
                app.desk.allow_earlier(&by.owner, new).await.map(Json)
            },
        ),
        tap!("/api/links/{id}/access", set_task_access),
        tap!("/api/links/{id}/unlink", unlink),
        tap!("/api/links/{id}/news", handle_news),
        show!("/api/projects", projects),
        show!("/api/projects/{id}/tasks", project_tasks, id),
        show!("/api/projects/{id}/lead/notes", lead_notes, id),
        show!("/api/projects/{id}/feedback", feedback, id),
        show!("/api/projects/{id}/trials", trials, id),
        show!("/api/projects/{id}/downloads", downloads, id),
        show!("/api/projects/{id}/accepts", who_accepts, id),
        show!("/api/projects/{id}/rules", rules, id),
        show!("/api/projects/{id}/may-create", may_create, id),
        show!("/api/projects/{id}/may-draft", may_draft_list, id),
        show!("/api/tasks/{id}/may-draft", may_draft, id),
        show!("/api/previews", previews),
        show!("/api/storage", storage),
        show!("/api/projects/{id}/proposals", proposals, id),
        show!("/api/projects/{id}/pause", pausing, id),
        show!("/api/projects/{id}/archive", archiving, id),
        show!("/api/needs-person", needs_person_in_space),
        show!(
            "/api/projects/{id}/needs-person",
            needs_person_in_project,
            id
        ),
        show!(
            "/api/initiatives/{id}/needs-person",
            needs_person_in_initiative,
            id
        ),
        show!("/api/needs-person/{id}/goes-on", would_go_on, id),
        show!("/api/accounts/{id}/budget", allowing, id),
        show!("/api/archived-projects", archived_projects),
        show!("/api/tasks", tasks),
        show!("/api/tasks/{id}", task, id),
        read(
            "/api/tasks/{id}/approval-plan",
            async |State(app): Host<D>, Path(id): Given, Query(switches): Query<Switches>| {
                app.desk
                    .approval_plan(&id, &switches.off, switches.choices.as_deref())
                    .await
                    .map(Json)
            },
        ),
        show!("/api/tasks/{id}/waits", could_wait, id),
        show!("/api/task-names/{id}", task_named, id),
        show!("/api/tasks/{id}/review-text", review_text, id),
        read(
            "/api/tasks/{id}/pull-request",
            async |State(app): Host<D>,
                   Path(id): Given,
                   Query(Accepting { result, change }): Query<Accepting>| {
                let (result, change) = (result.as_deref(), change.as_deref());
                let would = app.desk.pull_request(&id, result, change);
                would.await.map(Json)
            },
        ),
        show!("/api/initiatives", initiatives),
        show!("/api/initiatives/{id}", initiative, id),
        read(
            "/api/news",
            async |State(app): Host<D>, Query(part): Query<LogPart>| {
                app.desk.news(part).await.map(Json)
            },
        ),
        show!("/api/readers", readers),
        show!("/api/threads", threads),
        show!("/api/threads/{id}", thread, id),
        read(
            "/api/threads/{id}/messages",
            async |State(app): Host<D>, Path(id): Given, Query(part): Query<LogPart>| {
                app.desk.thread_talk(&id, part).await.map(Json)
            },
        ),
        read(
            "/api/threads/{id}/log",
            async |State(app): Host<D>, Path(id): Given, Query(part): Query<LogPart>| {
                app.desk.thread_log(&id, part).await.map(Json)
            },
        ),
        read(
            "/api/threads/{id}/log/{n}",
            async |State(app): Host<D>, Path((id, n)): Path<(String, i64)>| {
                app.desk.thread_step(&id, n).await.map(Json)
            },
        ),
        show!("/api/drafts", drafts),
        show!("/api/drafts/{id}", draft, id),
        show!("/api/accounts", accounts),
        show!("/api/favorites", favorites),
        show!("/api/accounts/{id}/models", models, id),
        read(
            "/api/step-plan",
            async |State(app): Host<D>, Query(choice): Query<StepChoice>| {
                app.desk.step_plan(choice).await.map(Json)
            },
        ),
        show!("/api/accounts/{id}/left", what_is_left, id),
        show!("/api/packs", packs),
        read(
            "/api/packs/{pack}/skills/{skill}",
            async |State(app): Host<D>, Path((pack, skill)): Path<(String, String)>| {
                app.desk.skill_text(&pack, &skill).await.map(Json)
            },
        ),
        show!("/api/bundles", bundles),
        show!("/api/left-runs", left_runs),
        show!("/api/workflow-copies", workflow_copies),
        tap!("/api/workflow-copies/{id}", save_workflow),
        show!("/api/workflow-uses", workflow_uses),
        read(
            "/api/repository",
            async |State(app): Host<D>, Query(Folder { folder }): Query<Folder>| {
                app.desk.repository(&folder).await.map(Json)
            },
        ),
        read(
            "/api/folders",
            async |State(app): Host<D>, Query(Around { at }): Query<Around>| {
                app.desk.folders(at).await.map(Json)
            },
        ),
        read(
            "/api/new-folder",
            async |State(app): Host<D>, Query(Named { name }): Query<Named>| {
                app.desk.new_folder(&name).await.map(Json)
            },
        ),
        read(
            "/api/tasks/{id}/design/{revision}",
            async |State(app): Host<D>, Path((id, revision)): Path<(String, i64)>| {
                app.desk.design_revision(&id, revision).await.map(Json)
            },
        ),
        read(
            "/api/phases/{id}/log",
            async |State(app): Host<D>, Path(id): Given, Query(part): Query<LogPart>| {
                app.desk.phase_log(&id, part).await.map(Json)
            },
        ),
        read(
            "/api/phases/{id}/log/{n}",
            async |State(app): Host<D>, Path((id, n)): Path<(String, i64)>| {
                app.desk.phase_step(&id, n).await.map(Json)
            },
        ),
        read(
            "/api/projects/{id}/lead/log",
            async |State(app): Host<D>, Path(id): Given, Query(part): Query<LogPart>| {
                app.desk.lead_log(&id, part).await.map(Json)
            },
        ),
        read(
            "/api/projects/{id}/lead/log/{n}",
            async |State(app): Host<D>, Path((id, n)): Path<(String, i64)>| {
                app.desk.lead_step(&id, n).await.map(Json)
            },
        ),
        read(
            "/api/projects/{id}/lead/messages",
            async |State(app): Host<D>, Path(id): Given, Query(part): Query<LogPart>| {
                app.desk.lead_talk(&id, part).await.map(Json)
            },
        ),
        read(
            "/api/projects/{id}/pull-request",
            async |State(app): Host<D>, Path(id): Given, Query(Link { link }): Query<Link>| {
                app.desk.incoming(&id, &link).await.map(Json)
            },
        ),
        read(
            "/api/phases/{id}/changes",
            async |State(app): Host<D>, Path(id): Given, Query(edits): Query<Edits>| {
                let since = edits.since.as_deref();
                app.desk.changes(&id, &edits.of, since).await.map(Json)
            },
        ),
        read(
            "/api/phases/{id}/newer-base",
            async |State(app): Host<D>,
                   Path(id): Given,
                   Query(Newer { of, save }): Query<Newer>| {
                app.desk.newer_base(&id, &of, save).await.map(Json)
            },
        ),
        change(
            "/api/projects",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(new)| {
                app.desk.add_project(&by.owner, new).await.map(Json)
            },
        ),
        change(
            "/api/new-folder",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(new)| {
                app.desk.create_folder(&by.owner, new).await.map(Json)
            },
        ),
        change(
            "/api/beginnings",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(new)| {
                app.desk.begin_with_lead(&by.owner, new).await.map(Json)
            },
        ),
        change(
            "/api/readers",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(allow)| {
                app.desk.allow_reader(&by.owner, allow).await.map(Json)
            },
        ),
        tap!("/api/readers/{id}/take-back", take_back_reader),
        tap!("/api/readers/{id}/drafts", let_draft),
        tap!("/api/drafts/{id}/opened", opened_draft),
        tap!("/api/drafts/{id}/throw-away", throw_away_draft),
        change(
            "/api/threads",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(start)| {
                app.desk.start_thread(&by.owner, start).await.map(Json)
            },
        ),
        tap!("/api/threads/{id}/messages", write_in_thread),
        tap!("/api/threads/{id}/messages/change", change_words_in_thread),
        tap!("/api/threads/{id}/messages/interrupt", interrupt_thread),
        tap!("/api/threads/{id}/stop", stop_thread),
        tap!("/api/threads/{id}/seen", see_thread),
        tap!("/api/threads/{id}/away", put_away),
        change(
            "/api/previews/stop",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(stop)| {
                app.desk.stop_preview(&by.owner, stop).await.map(Json)
            },
        ),
        change(
            "/api/storage/clear",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(clear)| {
                app.desk.clear_storage(&by.owner, clear).await.map(Json)
            },
        ),
        tap!("/api/projects/{id}/name", rename_project),
        tap!("/api/projects/{id}/settings", change_project),
        tap!("/api/projects/{id}/identity", set_identity),
        tap!("/api/projects/{id}/upstream", set_upstream),
        tap!("/api/projects/{id}/how-to-try", set_how_to_try),
        tap!("/api/projects/{id}/agent", set_agent),
        tap!("/api/projects/{id}/accepts", set_accepts),
        tap!("/api/projects/{id}/accepts/take-back", take_back_accepts),
        tap!("/api/projects/{id}/rules", set_rule),
        tap!("/api/projects/{id}/rules/end", end_rules),
        tap!("/api/projects/{id}/may-create", set_may_create),
        tap!("/api/projects/{id}/pause", pause),
        tap!("/api/projects/{id}/go-on", go_on),
        change(
            "/api/needs-person",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(body)| {
                app.desk.keep_in_space(&by.owner, body).await.map(Json)
            },
        ),
        change(
            "/api/needs-person/end",
            async |State(app): Host<D>, Extension(by): Extension<Visitor>, Sent(body)| {
                app.desk.end_keep_in_space(&by.owner, body).await.map(Json)
            },
        ),
        tap!("/api/projects/{id}/needs-person", keep_in_project),
        tap!("/api/projects/{id}/needs-person/end", end_keep_in_project),
        tap!("/api/initiatives/{id}/needs-person", keep_in_initiative),
        tap!(
            "/api/initiatives/{id}/needs-person/end",
            end_keep_in_initiative
        ),
        tap!("/api/projects/{id}/archive", archive_project),
        tap!("/api/projects/{id}/bring-back", bring_project_back),
        tap!("/api/projects/{id}/delete", delete_project),
        tap!("/api/tasks/{id}/go-on", choose_task),
        tap!("/api/tasks/{id}/hold", hold_task),
        tap!("/api/projects/{id}/trials", try_check),
        tap!("/api/projects/{id}/trials/stop", stop_trial),
        tap!("/api/projects/{id}/proposals/accept", accept_proposal),
        tap!("/api/projects/{id}/proposals/decline", decline_proposal),
        tap!("/api/projects/{id}/tasks", add_task),
        tap!("/api/projects/{id}/reviews", start_review),
        tap!("/api/projects/{id}/lead", set_lead),
        tap!("/api/projects/{id}/lead/stop", stop_lead),
        tap!("/api/projects/{id}/lead/refresh", refresh_lead),
        tap!("/api/projects/{id}/lead/messages", write_to_lead),
        tap!(
            "/api/projects/{id}/lead/messages/change",
            change_words_to_lead
        ),
        tap!("/api/projects/{id}/lead/messages/interrupt", interrupt_lead),
        tap!("/api/tasks/{id}/design", edit_design),
        tap!("/api/tasks/{id}/accept-brief", accept_brief),
        tap!("/api/tasks/{id}/approve", approve),
        tap!("/api/tasks/{id}/start-by-itself", start_by_itself),
        tap!("/api/tasks/{id}/ask-first", ask_first),
        tap!("/api/tasks/{id}/end-drafts", end_drafts),
        tap!("/api/tasks/{id}/leave-repair", leave_repair),
        tap!("/api/tasks/{id}/checks", renew_checks),
        tap!("/api/phases/{id}/start", start),
        tap!("/api/phases/{id}/continue", resume),
        tap!("/api/phases/{id}/stop", stop),
        tap!("/api/phases/{id}/notes", add_note),
        tap!("/api/phases/{id}/ask-at-limit", ask_at_limit),
        tap!("/api/phases/{id}/notes/change", change_note),
        tap!("/api/phases/{id}/notes/interrupt", interrupt_phase),
        tap!("/api/phases/{id}/result", decide_result),
        tap!("/api/phases/{id}/result/take", take_result),
        tap!("/api/phases/{id}/preview", start_preview),
        tap!("/api/phases/{id}/reopen", reopen),
        tap!("/api/phases/{id}/branch", add_branch),
        tap!("/api/phases/{id}/checks", run_checks),
        tap!("/api/phases/{id}/checks/stop", stop_check),
        tap!("/api/requests/{id}/answer", answer),
        tap!("/api/requests/{id}/take", take),
        tap!("/api/requests/{id}/ask-lead", ask_lead),
        tap!("/api/accounts/{id}/budget", set_budget),
        tap!("/api/accounts/{id}/favorite", set_favorite),
        tap!("/api/accounts/{id}/starts", set_starts),
        tap!("/api/accounts/{id}/at-limit", set_at_limit),
        tap!("/api/accounts/{id}/keeps", set_keeps),
        tap!("/api/left-runs/{id}/looked", looked),
        tap!("/api/accounts/{id}/ask", ask_tool),
        tap!("/api/projects/{id}/initiatives", add_initiative),
        tap!("/api/initiatives/{id}", change_initiative),
        tap!("/api/initiatives/{id}/complete", complete),
        tap!("/api/initiatives/{id}/reopen", open_initiative),
        tap!("/api/initiatives/{id}/let-rules-act", let_rules_act_for_all),
        tap!("/api/tasks/{id}/initiative", move_task),
        tap!("/api/projects/{id}/priority", set_project_priority),
        tap!("/api/initiatives/{id}/priority", set_initiative_priority),
        tap!("/api/tasks/{id}/priority", set_task_priority),
        tap!("/api/tasks/{id}/waits", set_plan),
        tap!("/api/tasks/{id}/points", say_point),
        tap!("/api/tasks/{id}/drop", drop_task),
        tap!("/api/tasks/{id}/take-up", take_up),
        tap!("/api/tasks/{id}/let-rules-act", let_rules_act),
        tap!("/api/tasks/{id}/leave-out", leave_out),
        tap!("/api/tasks/{id}/bring-back", bring_back),
        tap!("/api/tasks/{id}/pull-request", send_pull_request),
        tap!("/api/tasks/{id}/pull-request/finish", finish_pull_request),
        tap!("/api/tasks/{id}/pull-request/leave", leave_pull_request),
        tap!("/api/tasks/{id}/wish/decline", decline_wish),
        tap!("/api/tasks/{id}/wish/put-away", put_wish_away),
        tap!("/api/tasks/{id}/wish/let-rule-count", let_rule_count),
    ]
}

fn session(visitor: Option<&Visitor>, page_key: Option<String>, demo: bool) -> Json<Session> {
    Json(Session {
        signed_in: visitor.is_some(),
        owner: visitor.map(|v| v.owner.clone()),
        page_key,
        demo: visitor.filter(|_| demo).map(|_| true),
        began: visitor.map(|v| v.began),
        left: None,
    })
}

async fn who<D: OwnerDesk>(
    State(app): Host<D>,
    visitor: Option<Extension<Visitor>>,
    headers: HeaderMap,
) -> Json<Session> {
    let mut session = session(visitor.as_deref(), None, app.demo);
    if visitor.is_none()
        && let Some(began) = left(&app, &headers)
    {
        session.began = Some(began);
        session.left = Some(true);
        session.demo = app.demo.then_some(true);
    }
    session
}

async fn sign_in<D: OwnerDesk>(
    State(app): Host<D>,
    visitor: Option<Extension<Visitor>>,
    Sent(SignIn { code }): Sent<SignIn>,
) -> Result<Response, Refusal> {
    if let Some(visitor) = visitor {
        app.door.spend(&code);
        return Ok(session(Some(&visitor), None, app.demo).into_response());
    }
    let began = app.door.sign_in(&code)?;
    let cookie = set_cookie(app.port, &began.token);
    let session = session(Some(&began.visitor), Some(began.page_key), app.demo);
    Ok(([(header::SET_COOKIE, cookie)], session).into_response())
}

async fn sign_out<D: OwnerDesk>(
    State(app): Host<D>,
    Extension(visitor): Extension<Visitor>,
) -> impl IntoResponse {
    app.door.sign_out(&visitor);
    let gone = set_cookie(app.port, "") + "; Max-Age=0";
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, gone)])
}

fn set_cookie(port: u16, token: &str) -> String {
    let name = cookie_name(port);
    format!("{name}={token}; HttpOnly; SameSite=Strict; Path=/")
}

async fn events<D: OwnerDesk>(
    State(app): Host<D>,
    Extension(visitor): Extension<Visitor>,
    headers: HeaderMap,
) -> Response {
    let Ok(place) = app.streams.clone().try_acquire_owned() else {
        let message = "Too many Orchard pages are open. Close one and try again.";
        let refusal = Json(Refusal::new(Problem::Blocked, message));
        return (StatusCode::TOO_MANY_REQUESTS, refusal).into_response();
    };
    let mut beat = interval(app.limits.heartbeat);
    beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let cursor = headers.get("last-event-id").and_then(|id| id.to_str().ok());
    let page = Page {
        news: app.feed.listen(),
        feed: app.feed,
        cursor: cursor.map(String::from),
        visitor,
        stopping: app.stopping,
        beat,
        _place: place,
    };
    let events = stream::unfold(page, Page::next);
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        Body::from_stream(events),
    )
        .into_response()
}

/// One open page that follows what changes.
struct Page {
    feed: std::sync::Arc<Feed>,
    news: watch::Receiver<u64>,
    cursor: Option<String>,
    visitor: Visitor,
    stopping: watch::Receiver<bool>,
    beat: Interval,
    _place: OwnedSemaphorePermit,
}

impl Page {
    /// The next piece of the stream, or its end once the session is over. The beat also finds a
    /// session that ran out of time and a page that is gone.
    async fn next(mut self) -> Option<(Result<String, Infallible>, Self)> {
        let mut beat = false;
        loop {
            if self.visitor.is_over() || *self.stopping.borrow() {
                return None;
            }
            self.news.mark_unchanged();
            if let Some((cursor, changed)) = self.feed.since(self.cursor.as_deref()) {
                let data = serde_json::to_string(&changed).expect("lists of text are JSON");
                let event = format!("id: {cursor}\ndata: {data}\n\n");
                self.cursor = Some(cursor);
                return Some((Ok(event), self));
            }
            if beat {
                return Some((Ok("event: ping\ndata: {}\n\n".into()), self));
            }
            tokio::select! {
                () = self.visitor.ended() => {}
                _ = self.stopping.changed() => {}
                _ = self.news.changed() => {}
                _ = self.beat.tick() => beat = true,
            }
        }
    }
}
