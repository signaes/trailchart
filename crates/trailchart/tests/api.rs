//! API tests: auth, the full lifecycle over HTTP, conflicts and idempotency.

#![cfg(feature = "server")]

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use trailchart::server::{App, router};
use trailchart::store::{DEFAULT_PROJECT, Scope, Store};

const NOW: i64 = 1_700_000_000;

fn fixture() -> (Router, String, String) {
    let mut store = Store::open_in_memory().unwrap();
    let agent = store.add_token("hermes", Scope::Agent, None, NOW).unwrap();
    let human = store.add_token("human", Scope::Human, None, NOW).unwrap();
    (router(App::new(store)), agent, human)
}

async fn call(
    router: Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    let request = match body {
        Some(body) => builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1_000_000)
        .await
        .unwrap();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

#[tokio::test]
async fn health_needs_no_token() {
    let (app, _, _) = fixture();
    let (status, _) = call(app, "GET", "/health", None, None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn everything_else_needs_a_token() {
    let (app, _, _) = fixture();
    for (method, path) in [
        ("GET", "/api/v1/cards"),
        ("GET", "/api/v1/board"),
        ("POST", "/api/v1/settle"),
        ("GET", "/api/v1/tokens"),
    ] {
        let (status, body) = call(app.clone(), method, path, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_eq!(body["error"], "unauthorized");
    }

    let (status, _) = call(app, "GET", "/api/v1/cards", Some("tt_wrong"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn full_lifecycle_over_http() {
    let (app, agent, human) = fixture();

    let (status, card) = call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "demo-1", "title": "Fix rounding" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{card}");
    assert_eq!(card["state"], "idle");

    let (status, claimed) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(json!({ "kind": "claim", "expected_version": 1, "event_id": "e1", "lease": 600 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{claimed}");
    assert_eq!(claimed["card"]["state"], "in_progress");
    assert_eq!(claimed["event"]["actor"], "agent:hermes");

    let (status, done) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(json!({ "kind": "done", "expected_version": 2, "event_id": "e2", "reason": "tests green" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["card"]["state"], "done");
    assert_eq!(done["card"]["verified_at"], Value::Null);

    // An agent token may not accept its own work.
    let (status, refused) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(json!({ "kind": "verify", "expected_version": 3, "event_id": "e3" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, verified) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&human),
        Some(json!({ "kind": "verify", "expected_version": 3, "event_id": "e4" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{verified}");
    assert!(verified["card"]["verified_at"].as_i64().is_some());

    let (status, board) = call(app, "GET", "/api/v1/board", Some(&human), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(board["done"].as_array().unwrap().len(), 1);
    assert!(board["needs_you"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn stale_versions_get_409_with_both_numbers() {
    let (app, agent, _) = fixture();
    call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "demo-1", "title": "x" })),
    )
    .await;
    call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(json!({ "kind": "claim", "expected_version": 1, "event_id": "e1" })),
    )
    .await;

    let (status, body) = call(
        app,
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(json!({ "kind": "done", "expected_version": 1, "event_id": "e2" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["error"], "version_conflict");
    assert_eq!(body["expected"], 1);
    assert_eq!(body["actual"], 2);
}

#[tokio::test]
async fn replaying_an_event_id_changes_nothing() {
    let (app, agent, _) = fixture();
    call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "demo-1", "title": "x" })),
    )
    .await;

    let body = json!({ "kind": "claim", "expected_version": 1, "event_id": "same" });
    let (first_status, first) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(body.clone()),
    )
    .await;
    let (second_status, second) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/demo-1/commands",
        Some(&agent),
        Some(body),
    )
    .await;

    assert_eq!(first_status, StatusCode::OK);
    assert_eq!(second_status, StatusCode::OK);
    assert_eq!(first["replayed"], false);
    assert_eq!(second["replayed"], true);
    assert_eq!(first["card"]["version"], second["card"]["version"]);

    let (_, events) = call(
        app,
        "GET",
        "/api/v1/events?card=demo-1&limit=10",
        Some(&agent),
        None,
    )
    .await;
    // One creation plus one claim: a replay adds nothing, which is the point.
    let kinds: Vec<&str> = events
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["kind"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(kinds, vec!["claimed", "created"]);
    // The creation names its author: the token that asked for the card.
    assert_eq!(events[1]["actor"], "agent:hermes");
}

#[tokio::test]
async fn only_humans_manage_tokens() {
    let (app, agent, human) = fixture();

    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/v1/tokens",
        Some(&agent),
        Some(json!({ "agent": "opencode", "scope": "agent" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let (status, minted) = call(
        app.clone(),
        "POST",
        "/api/v1/tokens",
        Some(&human),
        Some(json!({ "agent": "opencode", "scope": "agent" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{minted}");
    let new_token = minted["token"].as_str().unwrap().to_owned();
    assert!(new_token.starts_with("tt_"));

    // The fresh token works immediately.
    let (status, _) = call(app.clone(), "GET", "/api/v1/cards", Some(&new_token), None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, revoked) = call(
        app.clone(),
        "DELETE",
        "/api/v1/tokens/opencode",
        Some(&human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(revoked["revoked"], 1);

    let (status, _) = call(app, "GET", "/api/v1/cards", Some(&new_token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn bad_input_is_400_not_500() {
    let (app, agent, _) = fixture();

    let (status, _) = call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "has space", "title": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = call(
        app,
        "POST",
        "/api/v1/cards/missing/commands",
        Some(&agent),
        Some(json!({ "kind": "claim", "expected_version": 1, "event_id": "e1" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn renew_moves_the_lease_and_not_the_state() {
    let (app, agent, _human) = fixture();

    call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "long-1", "title": "Forty minute build" })),
    )
    .await;

    let (_, claimed) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/long-1/commands",
        Some(&agent),
        Some(json!({ "kind": "claim", "expected_version": 1, "event_id": "r1", "lease": 60 })),
    )
    .await;
    let first_expiry = claimed["card"]["lease_expires_at"].as_i64().unwrap();

    let (status, renewed) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/long-1/commands",
        Some(&agent),
        Some(json!({ "kind": "renew", "expected_version": 2, "event_id": "r2", "lease": 7200 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    assert_eq!(renewed["card"]["state"], "in_progress");
    assert_eq!(
        renewed["card"]["attempts"], 1,
        "renewing is not a new attempt"
    );
    assert!(
        renewed["card"]["lease_expires_at"].as_i64().unwrap() > first_expiry,
        "the lease must move forward: {renewed}"
    );
    assert_eq!(renewed["event"]["kind"], "renewed");
    assert_eq!(renewed["event"]["from"], "in_progress");
    assert_eq!(renewed["event"]["to"], "in_progress");

    // A stale version is still a conflict, so renewal cannot paper over a race.
    let (status, conflict) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/long-1/commands",
        Some(&agent),
        Some(json!({ "kind": "renew", "expected_version": 2, "event_id": "r3", "lease": 7200 })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{conflict}");
}

/// Like `call`, but states an intended actor, the way the CLI does.
async fn call_as(
    router: Router,
    path: &str,
    token: &str,
    actor: &str,
    body: Value,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer {token}"))
        .header("x-trailchart-actor", actor)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1_000_000)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn a_token_cannot_act_as_another_agent() {
    let (app, agent, _human) = fixture();
    call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "demo-2", "title": "Impersonation" })),
    )
    .await;

    let (status, body) = call_as(
        app.clone(),
        "/api/v1/cards/demo-2/commands",
        &agent,
        "agent:opencode",
        json!({ "kind": "claim", "expected_version": 1, "event_id": "i1", "lease": 60 }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .contains("this token is"),
        "{body}"
    );

    // The same header with the right identity is accepted.
    let (status, ok) = call_as(
        app,
        "/api/v1/cards/demo-2/commands",
        &agent,
        "agent:hermes",
        json!({ "kind": "claim", "expected_version": 1, "event_id": "i2", "lease": 60 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ok}");
    assert_eq!(ok["card"]["state"], "in_progress");
}

#[tokio::test]
async fn a_human_can_close_work_they_did_themselves() {
    let (app, agent, human) = fixture();
    call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&agent),
        Some(json!({ "id": "by-hand", "title": "Fixed by hand" })),
    )
    .await;

    // An agent token may not use the human path.
    let (status, refused) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/by-hand/commands",
        Some(&agent),
        Some(json!({ "kind": "human_done", "expected_version": 1, "event_id": "h1", "reason": "sneaky" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    // The human closes it, and the acceptance is recorded in the same act.
    let (status, closed) = call(
        app.clone(),
        "POST",
        "/api/v1/cards/by-hand/commands",
        Some(&human),
        Some(json!({ "kind": "human_done", "expected_version": 1, "event_id": "h2", "reason": "wrote it myself" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{closed}");
    assert_eq!(closed["card"]["state"], "done");
    assert!(closed["card"]["verified_at"].as_i64().is_some(), "{closed}");
    assert_eq!(closed["card"]["owner"], Value::Null);
    assert_eq!(closed["event"]["kind"], "human_completed");
    assert_eq!(closed["event"]["actor"], "human");

    // And it is not a way out of `done`: reopen first.
    let (status, again) = call(
        app,
        "POST",
        "/api/v1/cards/by-hand/commands",
        Some(&human),
        Some(json!({ "kind": "human_done", "expected_version": 2, "event_id": "h3", "reason": "again" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
}

#[tokio::test]
async fn an_unbound_agent_token_may_create_a_project() {
    let (app, agent, human) = fixture();
    let body = json!({ "slug": "demo" });
    let (status, project) = call(
        app.clone(),
        "POST",
        "/api/v1/projects",
        Some(&agent),
        Some(json!({ "slug": "demo", "title": "Demo" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{project}");
    assert_eq!(project["slug"], "demo");
    assert_eq!(project["cards"], 0);

    // Idempotence is not a thing here: a second create of the same slug is refused.
    let (status, duplicate) = call(
        app.clone(),
        "POST",
        "/api/v1/projects",
        Some(&agent),
        Some(body),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{duplicate}");

    // A human is never bound, so the same endpoint stays open to it.
    let (status, other) = call(
        app,
        "POST",
        "/api/v1/projects",
        Some(&human),
        Some(json!({ "slug": "human-made" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{other}");
}

#[tokio::test]
async fn a_bound_agent_token_cannot_create_another_project() {
    let mut store = Store::open_in_memory().unwrap();
    store.create_project("bound", None, NOW).unwrap();
    let bound = store
        .add_token("bound-agent", Scope::Agent, Some("bound"), NOW)
        .unwrap();
    let app = router(App::new(store));

    let (status, body) = call(
        app.clone(),
        "POST",
        "/api/v1/projects",
        Some(&bound),
        Some(json!({ "slug": "other" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "forbidden");
    let message = body["message"].as_str().unwrap_or_default();
    assert!(message.contains("bound to project 'bound'"), "{message}");
    assert!(
        message.contains("cannot create another project"),
        "{message}"
    );

    // The binding confines the token, it does not disable it: its own project still works.
    let (status, card) = call(
        app,
        "POST",
        "/api/v1/cards",
        Some(&bound),
        Some(json!({ "id": "bound-1", "project": "bound" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{card}");
}

#[tokio::test]
async fn a_card_names_its_project_and_reads_can_be_narrowed() {
    let (app, _, human) = fixture();
    call(
        app.clone(),
        "POST",
        "/api/v1/projects",
        Some(&human),
        Some(json!({ "slug": "demo" })),
    )
    .await;

    let (status, card) = call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&human),
        Some(json!({ "id": "demo-1", "project": "demo" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(card["project"], "demo");

    let (_, loose) = call(
        app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&human),
        Some(json!({ "id": "misc-1" })),
    )
    .await;
    assert_eq!(
        loose["project"], DEFAULT_PROJECT,
        "no project means the one named for nobody in particular"
    );

    let (status, narrowed) = call(
        app.clone(),
        "GET",
        "/api/v1/cards?project=demo",
        Some(&human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(narrowed.as_array().unwrap().len(), 1);
    assert_eq!(narrowed[0]["id"], "demo-1");

    let (_, everything) = call(app.clone(), "GET", "/api/v1/cards", Some(&human), None).await;
    assert_eq!(everything.as_array().unwrap().len(), 2);

    let (_, board) = call(app, "GET", "/api/v1/board?project=demo", Some(&human), None).await;
    assert_eq!(board["idle"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_missing_card_is_named_once() {
    let (app, _, human) = fixture();
    let (status, body) = call(
        app,
        "GET",
        "/api/v1/cards/does-not-exist",
        Some(&human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["message"], "no card 'does-not-exist'");
}

#[tokio::test]
async fn an_unknown_project_is_a_404_naming_the_project() {
    let (app, _, human) = fixture();
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/cards",
        Some(&human),
        Some(json!({ "id": "x-1", "project": "ghost" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["message"], "no project 'ghost'");
}
