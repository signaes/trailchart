//! A token bound to a project, and revoking exactly one token over HTTP.

#![cfg(feature = "server")]

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;
use trailchart::server::{App, router};
use trailchart::store::{Scope, Store, handle, hash_token};

const NOW: i64 = 1_700_000_000;

/// A board with two projects, a card in `beta`, and three tokens: one agent
/// token bound to `alpha`, one legacy (unbound) token for the same agent, and
/// the human's.
struct Board {
    app: Router,
    bound: String,
    legacy: String,
    human: String,
}

fn board() -> Board {
    let mut store = Store::open_in_memory().unwrap();
    store.create_project("alpha", None, NOW).unwrap();
    store.create_project("beta", None, NOW).unwrap();
    store
        .create("beta", "beta-1", "Lives in beta", None, NOW)
        .unwrap();
    let bound = store
        .add_token("hermes", Scope::Agent, Some("alpha"), NOW)
        .unwrap();
    let legacy = store.add_token("hermes", Scope::Agent, None, NOW).unwrap();
    let human = store.add_token("human", Scope::Human, None, NOW).unwrap();
    Board {
        app: router(App::new(store)),
        bound,
        legacy,
        human,
    }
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

fn claim(version: u64, event: &str) -> Value {
    json!({ "kind": "claim", "expected_version": version, "event_id": event, "lease": 600 })
}

#[tokio::test]
async fn a_bound_agent_token_is_refused_on_another_projects_card() {
    let board = board();
    let (status, body) = call(
        board.app.clone(),
        "POST",
        "/api/v1/cards/beta-1/commands",
        Some(&board.bound),
        Some(claim(1, "b1")),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body["error"], "forbidden");
    let message = body["message"].as_str().unwrap_or_default();
    assert!(message.contains("'alpha'"), "names its own: {message}");
    assert!(message.contains("'beta'"), "names the card's: {message}");

    // Nothing moved: a refused write is not a partial write.
    let (_, card) = call(
        board.app.clone(),
        "GET",
        "/api/v1/cards/beta-1",
        Some(&board.human),
        None,
    )
    .await;
    assert_eq!(card["state"], "idle");
    assert_eq!(card["version"], 1);
}

#[tokio::test]
async fn a_legacy_token_and_a_human_still_reach_every_project() {
    let board = board();
    let (status, claimed) = call(
        board.app.clone(),
        "POST",
        "/api/v1/cards/beta-1/commands",
        Some(&board.legacy),
        Some(claim(1, "l1")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{claimed}");
    assert_eq!(claimed["card"]["state"], "in_progress");

    // The human overrides the claim, and a human token is never confined.
    let (status, released) = call(
        board.app,
        "POST",
        "/api/v1/cards/beta-1/commands",
        Some(&board.human),
        Some(json!({ "kind": "force_release", "expected_version": 2, "event_id": "h1", "reason": "wrong agent" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{released}");
}

#[tokio::test]
async fn a_bound_agent_creates_in_its_own_project_and_nowhere_else() {
    let board = board();
    let (status, card) = call(
        board.app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&board.bound),
        Some(json!({ "id": "alpha-1", "title": "Mine" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{card}");
    assert_eq!(card["project"], "alpha", "the bound project, not default");

    let (status, refused) = call(
        board.app.clone(),
        "POST",
        "/api/v1/cards",
        Some(&board.bound),
        Some(json!({ "id": "beta-2", "title": "Theirs", "project": "beta" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let message = refused["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("'alpha'") && message.contains("'beta'"),
        "{message}"
    );
}

#[tokio::test]
async fn a_bound_agent_reads_only_its_own_project() {
    let board = board();
    let (status, listed) = call(
        board.app.clone(),
        "GET",
        "/api/v1/cards",
        Some(&board.bound),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        listed.as_array().unwrap().is_empty(),
        "a bound token sees its project, not the board: {listed}"
    );

    let (status, refused) = call(
        board.app.clone(),
        "GET",
        "/api/v1/cards?project=beta",
        Some(&board.bound),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, refused) = call(
        board.app.clone(),
        "GET",
        "/api/v1/cards/beta-1",
        Some(&board.bound),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    // The legacy token is unbound, so it still sees everything.
    let (_, everything) = call(board.app, "GET", "/api/v1/cards", Some(&board.legacy), None).await;
    assert_eq!(everything.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn revoking_by_handle_leaves_the_other_token_working() {
    let board = board();
    let target = handle(&hash_token(&board.bound));

    let (status, revoked) = call(
        board.app.clone(),
        "DELETE",
        &format!("/api/v1/tokens?id={target}"),
        Some(&board.human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert_eq!(revoked["revoked"], 1);

    let (status, _) = call(
        board.app.clone(),
        "GET",
        "/api/v1/cards",
        Some(&board.bound),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "the revoked one is dead");

    let (status, _) = call(
        board.app.clone(),
        "GET",
        "/api/v1/cards",
        Some(&board.legacy),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the other one still authenticates");

    // Revoking twice is a no-op, not an error.
    let (status, again) = call(
        board.app,
        "DELETE",
        &format!("/api/v1/tokens?id={target}"),
        Some(&board.human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["revoked"], 0);
}

#[tokio::test]
async fn an_ambiguous_handle_is_refused_with_the_count() {
    let mut store = Store::open_in_memory().unwrap();
    let human = store.add_token("human", Scope::Human, None, NOW).unwrap();
    for _ in 0..40 {
        store.add_token("hermes", Scope::Agent, None, NOW).unwrap();
    }
    let app = router(App::new(store));

    let (_, listed) = call(app.clone(), "GET", "/api/v1/tokens", Some(&human), None).await;
    let handles: Vec<String> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["handle"].as_str().unwrap_or_default().to_owned())
        .collect();
    // Forty handles over sixteen first characters: one prefix is shared.
    let prefix = handles
        .iter()
        .map(|handle| handle[..1].to_owned())
        .find(|prefix| handles.iter().filter(|h| h.starts_with(prefix)).count() >= 2)
        .expect("a shared prefix");
    let count = handles.iter().filter(|h| h.starts_with(&prefix)).count();

    let (status, body) = call(
        app,
        "DELETE",
        &format!("/api/v1/tokens?id={prefix}"),
        Some(&human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .contains(&format!("matches {count} tokens")),
        "{body}"
    );
}

#[tokio::test]
async fn naming_both_or_neither_target_is_a_usage_error() {
    let board = board();
    for path in ["/api/v1/tokens", "/api/v1/tokens?id=abc&agent=hermes"] {
        let (status, body) =
            call(board.app.clone(), "DELETE", path, Some(&board.human), None).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
        assert_eq!(body["error"], "invalid");
    }

    // The path form keeps its meaning: every token of the agent.
    let (status, revoked) = call(
        board.app,
        "DELETE",
        "/api/v1/tokens/hermes",
        Some(&board.human),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert_eq!(revoked["revoked"], 2);
}

#[tokio::test]
async fn a_human_token_cannot_be_bound_to_a_project() {
    let mut store = Store::open_in_memory().unwrap();
    store.create_project("alpha", None, NOW).unwrap();
    let human = store.add_token("human", Scope::Human, None, NOW).unwrap();
    let app = router(App::new(store));
    let (status, body) = call(
        app,
        "POST",
        "/api/v1/tokens",
        Some(&human),
        Some(json!({ "agent": "human", "scope": "human", "project": "alpha" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap_or_default()
            .contains("spans every project"),
        "{body}"
    );
}
