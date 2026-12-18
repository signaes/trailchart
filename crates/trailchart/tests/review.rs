//! Review: a bound annotation on a done card, the independence rule, and the
//! rejection edge back to `in_progress`.

use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output};

use trailchart::protocol::{BoardFile, CardDoc, CardMeta};
use trailchart::state::{
    Actor, AgentId, BlockedOn, Card, CardId, CardState, Command, EventKind, ReviewDecision,
    TransitionError, apply, approve_review, decide_review, reject_review,
};
use trailchart::store::{DEFAULT_PROJECT, Store, StoreError};

const T0: i64 = 1_700_000_000;

fn agent(name: &str) -> AgentId {
    AgentId::parse(name).expect("valid agent id")
}

fn cid(id: &str) -> CardId {
    CardId::parse(id).expect("valid card id")
}

fn card_in(state: CardState) -> Card {
    let mut c = Card::new(cid("demo-1"), T0);
    match state {
        CardState::Idle => {}
        CardState::InProgress => {
            c.state = CardState::InProgress;
            c.owner = Some(agent("hermes"));
            c.lease_expires_at = Some(T0 + 600);
            c.attempts = 1;
            c.version = 2;
        }
        CardState::Blocked => {
            c.state = CardState::Blocked;
            c.owner = Some(agent("hermes"));
            c.blocked_on = Some(BlockedOn::Human);
            c.blocked_reason = Some("which host?".to_owned());
            c.version = 2;
        }
        CardState::Done => {
            c.state = CardState::Done;
            c.owner = Some(agent("hermes"));
            c.attempts = 1;
            c.version = 3;
        }
    }
    c.check_invariants().expect("fixture is legal");
    c
}

#[test]
fn decide_table_covers_independence_staleness_and_allow() {
    let hermes = agent("hermes");
    let opencode = agent("opencode");
    let cases: Vec<(Option<&AgentId>, &AgentId, u64, u64, ReviewDecision)> = vec![
        (Some(&hermes), &hermes, 3, 3, ReviewDecision::SameAgent),
        (Some(&hermes), &opencode, 3, 3, ReviewDecision::Allow),
        (
            Some(&hermes),
            &opencode,
            2,
            3,
            ReviewDecision::Stale {
                reviewed: 2,
                current: 3,
            },
        ),
        (
            Some(&hermes),
            &hermes,
            2,
            3,
            ReviewDecision::Stale {
                reviewed: 2,
                current: 3,
            },
        ),
        (None, &opencode, 1, 1, ReviewDecision::Allow),
        (
            None,
            &opencode,
            1,
            2,
            ReviewDecision::Stale {
                reviewed: 1,
                current: 2,
            },
        ),
    ];
    for (owner, reviewer, reviewed, current, expected) in cases {
        assert_eq!(
            decide_review(owner, reviewer, reviewed, current),
            expected,
            "owner={owner:?} reviewer={reviewer} {reviewed}->{current}"
        );
    }
}

#[test]
fn review_and_reject_state_table() {
    use CardState::{Blocked, Done, Idle, InProgress};
    let opencode = agent("opencode");
    let cases: Vec<(CardState, bool, &'static str)> = vec![
        (Idle, false, "Illegal"),
        (InProgress, false, "Illegal"),
        (Blocked, false, "Illegal"),
        (Done, false, "Allow"),
        (Idle, true, "Illegal"),
        (InProgress, true, "Illegal"),
        (Blocked, true, "Illegal"),
        (Done, true, "Allow"),
    ];
    for (state, reject, expected) in cases {
        let card = card_in(state);
        let result = if reject {
            reject_review(&card, &opencode, card.version, "tests fail", T0 + 10)
                .map(|t| t.card)
                .map_err(|e| format!("{e:?}"))
        } else {
            approve_review(&card, &opencode, card.version, "ran: tests", T0 + 10)
                .map(|(c, _)| c)
                .map_err(|e| format!("{e:?}"))
        };
        match (result, expected) {
            (Ok(card), "Allow") => {
                if reject {
                    assert_eq!(card.state, CardState::InProgress);
                } else {
                    assert_eq!(card.state, CardState::Done);
                }
                card.check_invariants().expect("legal result");
            }
            (Err(debug), "Illegal") => assert!(debug.contains("Illegal"), "{state}: {debug}"),
            (other, expected) => {
                panic!("{state} reject={reject}: expected {expected}, got {other:?}")
            }
        }
    }
}

#[test]
fn approve_is_an_annotation_and_a_transition_voids_it() {
    let card = card_in(CardState::Done);
    let opencode = agent("opencode");
    let (reviewed, event) =
        approve_review(&card, &opencode, card.version, "ran: cargo test", T0 + 10)
            .expect("a second agent may review");
    assert_eq!(reviewed.state, CardState::Done, "not a fifth state");
    assert_eq!(
        reviewed.version, card.version,
        "an annotation does not move version"
    );
    assert_eq!(reviewed.updated_at, card.updated_at);
    assert_eq!(reviewed.reviewed_by, Some(opencode.clone()));
    assert_eq!(reviewed.reviewed_at, Some(T0 + 10));
    assert_eq!(reviewed.reviewed_version, Some(card.version));
    assert_eq!(reviewed.evidence.as_deref(), Some("ran: cargo test"));
    assert!(reviewed.review_is_current());
    assert_eq!(event.kind, EventKind::Reviewed);
    assert_eq!(event.from, CardState::Done);
    assert_eq!(event.to, CardState::Done);
    assert_eq!(event.version, card.version);

    let verified = apply(
        &reviewed,
        &Actor::Human,
        &Command::verify(reviewed.version),
        T0 + 20,
    )
    .expect("the human accepts");
    assert_eq!(verified.card.state, CardState::Done);
    assert_eq!(
        verified.card.reviewed_by,
        Some(opencode.clone()),
        "the acceptance keeps who reviewed it: it is the evidence for the acceptance"
    );
    assert!(
        !verified.card.review_is_current(),
        "and the currency ends, because the card moved"
    );
}

#[test]
fn reject_returns_to_in_progress_and_carries_the_reason() {
    let card = card_in(CardState::Done);
    let opencode = agent("opencode");
    let reviewed = approve_review(&card, &opencode, card.version, "ran: cargo test", T0 + 10)
        .expect("review first")
        .0;
    let transition = reject_review(
        &reviewed,
        &opencode,
        reviewed.version,
        "the test was skipped",
        T0 + 20,
    )
    .expect("a second agent may reject");
    let next = transition.card;
    assert_eq!(next.state, CardState::InProgress);
    assert_eq!(
        next.owner,
        Some(agent("hermes")),
        "the author gets the work back"
    );
    assert!(next.lease_expires_at.is_some(), "in_progress needs a lease");
    assert_eq!(next.reopens, card.reopens + 1);
    assert_eq!(next.version, card.version + 1);
    assert!(next.reviewed_by.is_none(), "rejection voids the review");
    assert_eq!(transition.event.kind, EventKind::Reopened);
    assert_eq!(transition.event.from, CardState::Done);
    assert_eq!(transition.event.to, CardState::InProgress);
    assert_eq!(
        transition.event.reason.as_deref(),
        Some("the test was skipped")
    );
    assert_eq!(transition.event.actor, "agent:opencode");
    next.check_invariants().expect("rejected card is legal");
}

#[test]
fn owner_and_stale_reviews_are_refused_with_named_details() {
    let card = card_in(CardState::Done);
    let hermes = agent("hermes");
    let opencode = agent("opencode");

    let err = approve_review(&card, &hermes, card.version, "ran: tests", T0 + 1)
        .expect_err("the owner cannot review its own work");
    let message = err.to_string();
    assert!(
        matches!(err, TransitionError::ReviewByOwner { .. }),
        "{err:?}"
    );
    assert!(
        message.contains("'hermes'") && message.contains("owned by agent 'hermes'"),
        "the message names both identities: {message}"
    );

    let err = approve_review(&card, &opencode, card.version - 1, "ran: tests", T0 + 1)
        .expect_err("a stale review must be refused");
    let message = err.to_string();
    assert!(
        matches!(
            err,
            TransitionError::StaleReview {
                reviewed: 2,
                current: 3
            }
        ),
        "{err:?}"
    );
    assert!(
        message.contains("version 2") && message.contains("version 3"),
        "the message names the version it read: {message}"
    );

    let err = reject_review(&card, &hermes, card.version, "no", T0 + 1)
        .expect_err("the owner cannot reject its own work");
    assert!(
        matches!(err, TransitionError::ReviewByOwner { .. }),
        "{err:?}"
    );

    let err = approve_review(&card, &opencode, card.version, "   ", T0 + 1)
        .expect_err("evidence is mandatory");
    assert!(matches!(err, TransitionError::EmptyEvidence), "{err:?}");
}

fn store_with_done_card() -> (Store, AgentId, AgentId) {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(DEFAULT_PROJECT, "demo-1", "work", None, T0)
        .unwrap();
    let hermes = agent("hermes");
    let opencode = agent("opencode");
    store
        .apply(
            "demo-1",
            &Actor::Agent(hermes.clone()),
            &Command::claim(600, 1),
            "c",
            T0 + 1,
        )
        .unwrap();
    store
        .apply(
            "demo-1",
            &Actor::Agent(hermes.clone()),
            &Command::done(Some("finished"), 2),
            "d",
            T0 + 2,
        )
        .unwrap();
    (store, hermes, opencode)
}

#[test]
fn store_review_is_an_event_and_leaves_the_version_alone() {
    let (mut store, hermes, opencode) = store_with_done_card();
    let outcome = store
        .review("demo-1", &opencode, 3, "ran: cargo test", "r1", T0 + 5)
        .expect("a second agent may review");
    assert_eq!(outcome.card.state, "done");
    assert_eq!(outcome.card.version, 3);
    assert_eq!(outcome.card.reviewed_by.as_deref(), Some("opencode"));
    assert_eq!(outcome.card.reviewed_at, Some(T0 + 5));
    assert_eq!(outcome.card.reviewed_version, Some(3));
    assert_eq!(outcome.card.evidence.as_deref(), Some("ran: cargo test"));
    assert_eq!(outcome.event.kind, EventKind::Reviewed);
    assert_eq!(outcome.event.version, 3);

    let events = store.events(Some("demo-1"), None, None, 0).unwrap();
    let kinds: Vec<&str> = events.iter().map(|event| event.kind.as_str()).collect();
    assert_eq!(kinds, vec!["reviewed", "completed", "claimed", "created"]);

    let err = store
        .review("demo-1", &hermes, 3, "ran: tests", "r2", T0 + 6)
        .unwrap_err();
    let message = err.to_string();
    assert!(matches!(err, StoreError::Rejected(_)), "{err:?}");
    assert!(
        message.contains("hermes") && message.contains("cannot review"),
        "{message}"
    );
    assert_eq!(
        message.matches("hermes").count(),
        2,
        "names both identities: {message}"
    );

    let err = store
        .review("demo-1", &opencode, 2, "ran: tests", "r3", T0 + 6)
        .unwrap_err();
    let message = err.to_string();
    assert!(
        message.contains("version 2") && message.contains("version 3"),
        "{message}"
    );

    let err = store
        .review("demo-1", &opencode, 3, "  ", "r4", T0 + 6)
        .unwrap_err();
    assert!(matches!(err, StoreError::Invalid(_)), "{err:?}");
}

#[test]
fn a_later_store_transition_voids_the_review() {
    let (mut store, _, opencode) = store_with_done_card();
    store
        .review("demo-1", &opencode, 3, "ran: tests", "r1", T0 + 5)
        .unwrap();
    let viewed = store.get("demo-1").unwrap().unwrap();
    assert_eq!(viewed.reviewed_by.as_deref(), Some("opencode"));
    assert!(viewed.is_review_current());

    let verified = store
        .apply("demo-1", &Actor::Human, &Command::verify(3), "v1", T0 + 10)
        .unwrap();
    assert_eq!(verified.card.state, "done");
    assert_eq!(verified.card.version, 4);
    assert_eq!(verified.card.reviewed_by.as_deref(), Some("opencode"));
    assert_eq!(verified.card.reviewed_version, Some(3));
    assert!(!verified.card.is_review_current());
}

#[test]
fn store_reject_returns_to_in_progress_and_the_reason_is_in_the_log() {
    let (mut store, hermes, opencode) = store_with_done_card();
    store
        .review("demo-1", &opencode, 3, "ran: tests", "r1", T0 + 5)
        .unwrap();
    let outcome = store
        .reject_review(
            "demo-1",
            &opencode,
            3,
            "the test was skipped",
            "rj1",
            T0 + 10,
        )
        .expect("a second agent may reject");
    assert_eq!(outcome.card.state, "in_progress");
    assert_eq!(outcome.card.owner.as_deref(), Some(hermes.as_str()));
    assert_eq!(outcome.card.version, 4);
    assert_eq!(outcome.card.reviewed_by, None);
    assert_eq!(outcome.event.kind, EventKind::Reopened);
    assert_eq!(
        outcome.event.reason.as_deref(),
        Some("the test was skipped")
    );

    let events = store.events(Some("demo-1"), None, None, 0).unwrap();
    assert_eq!(events[0].kind.as_str(), "reopened");
    assert_eq!(events[0].reason.as_deref(), Some("the test was skipped"));

    let err = store
        .reject_review("demo-1", &opencode, 4, " ", "rj2", T0 + 11)
        .unwrap_err();
    assert!(matches!(err, StoreError::Invalid(_)), "{err:?}");
}

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trailchart-review-{}", uuid::Uuid::new_v4()));
    dir.join("board.db")
}

fn tt(db: &Path, args: &[&str]) -> Output {
    let mut command = Process::new(env!("CARGO_BIN_EXE_tt"));
    for name in [
        "TT_SERVER",
        "TT_TOKEN",
        "TT_PROJECT",
        "TT_AGENT",
        "TT_DB",
        "TT_EVENT_ID",
        "TT_SOURCE",
    ] {
        command.env_remove(name);
    }
    command
        .args(args)
        .arg("--db")
        .arg(db)
        .output()
        .expect("tt must run")
}

fn ok(output: &Output, what: &str) -> String {
    assert!(
        output.status.success(),
        "{what} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn cli_review_refuses_owner_stale_and_empty_evidence_and_shows_in_log() {
    let db = temp_db();
    ok(&tt(&db, &["add", "demo-1", "--title", "work"]), "add");
    ok(&tt(&db, &["claim", "demo-1", "--as", "hermes"]), "claim");
    ok(
        &tt(
            &db,
            &["done", "demo-1", "--as", "hermes", "--reason", "finished"],
        ),
        "done",
    );

    let owner = tt(
        &db,
        &[
            "review",
            "demo-1",
            "--as",
            "hermes",
            "--evidence",
            "ran: tests",
        ],
    );
    assert_eq!(owner.status.code(), Some(4), "{owner:?}");
    let stderr = String::from_utf8_lossy(&owner.stderr);
    assert!(
        stderr.contains("agent 'hermes'") && stderr.contains("owned by agent 'hermes'"),
        "names both identities: {stderr}"
    );

    let stale = tt(
        &db,
        &[
            "review",
            "demo-1",
            "--as",
            "opencode",
            "--evidence",
            "ran: tests",
            "--version",
            "2",
        ],
    );
    assert_eq!(stale.status.code(), Some(4), "{stale:?}");
    let stderr = String::from_utf8_lossy(&stale.stderr);
    assert!(
        stderr.contains("version 2") && stderr.contains("version 3"),
        "names the version it read: {stderr}"
    );

    for args in [
        vec!["review", "demo-1", "--as", "opencode"],
        vec!["review", "demo-1", "--as", "opencode", "--evidence", "   "],
    ] {
        let empty = tt(&db, &args);
        assert_eq!(empty.status.code(), Some(1), "{args:?}: {empty:?}");
    }

    let approved = ok(
        &tt(
            &db,
            &[
                "review",
                "demo-1",
                "--as",
                "opencode",
                "--evidence",
                "ran: cargo test; read: diff; not checked: e2e",
            ],
        ),
        "review",
    );
    assert!(approved.contains("reviewed"), "{approved}");

    let shown = ok(&tt(&db, &["show", "demo-1", "--json"]), "show");
    let shown: serde_json::Value = serde_json::from_str(&shown).expect("json");
    let card = &shown["card"];
    assert_eq!(card["state"], "done");
    assert_eq!(card["version"], 3, "review does not move the version");
    assert_eq!(card["reviewed_by"], "opencode");
    assert_eq!(card["reviewed_version"], 3);
    assert!(
        card["reviewed_at"].as_i64().is_some_and(|at| at >= T0),
        "reviewed_at is unix seconds: {card}"
    );
    assert!(
        card["evidence"]
            .as_str()
            .unwrap_or_default()
            .contains("not checked: e2e"),
        "{card}"
    );

    let log = ok(&tt(&db, &["log", "demo-1"]), "log");
    assert!(log.contains("reviewed"), "{log}");
    assert!(log.contains("not checked: e2e"), "{log}");

    // A later transition voids the annotation; the card shows unreviewed again.
    ok(&tt(&db, &["verify", "demo-1"]), "verify");
    let shown = ok(&tt(&db, &["show", "demo-1", "--json"]), "show after verify");
    let shown: serde_json::Value = serde_json::from_str(&shown).expect("json");
    let card = &shown["card"];
    assert_eq!(card["state"], "done");
    assert!(
        !card["reviewed_by"].is_null(),
        "the acceptance keeps the reviewer it leaned on: {card}"
    );
}

#[test]
fn cli_reject_returns_to_in_progress_and_records_the_reason() {
    let db = temp_db();
    ok(&tt(&db, &["add", "demo-1", "--title", "work"]), "add");
    ok(&tt(&db, &["claim", "demo-1", "--as", "hermes"]), "claim");
    ok(
        &tt(
            &db,
            &["done", "demo-1", "--as", "hermes", "--reason", "finished"],
        ),
        "done",
    );

    let missing = tt(&db, &["review", "demo-1", "--as", "opencode", "--reject"]);
    assert_eq!(missing.status.code(), Some(1), "{missing:?}");

    ok(
        &tt(
            &db,
            &[
                "review",
                "demo-1",
                "--as",
                "opencode",
                "--reject",
                "--reason",
                "the test was skipped",
            ],
        ),
        "reject",
    );

    let shown = ok(&tt(&db, &["show", "demo-1", "--json"]), "show");
    let shown: serde_json::Value = serde_json::from_str(&shown).expect("json");
    let card = &shown["card"];
    assert_eq!(card["state"], "in_progress");
    assert_eq!(card["owner"], "hermes");
    assert!(card["reviewed_by"].is_null(), "{card}");

    let log = ok(&tt(&db, &["log", "demo-1"]), "log");
    assert!(log.contains("reopened"), "{log}");
    assert!(log.contains("the test was skipped"), "{log}");
}

fn temp_repo() -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("trailchart-review-files-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("trailchart/demo/cards")).unwrap();
    std::fs::create_dir_all(root.join("home")).unwrap();
    let board = BoardFile::new("demo", "Demo");
    std::fs::write(
        root.join("trailchart/demo/board.toml"),
        board.render().unwrap(),
    )
    .unwrap();
    root
}

fn file_tt(root: &Path, args: &[&str]) -> Output {
    let mut command = Process::new(env!("CARGO_BIN_EXE_tt"));
    for name in [
        "TT_SERVER",
        "TT_TOKEN",
        "TT_DB",
        "TT_PROJECT",
        "TT_AGENT",
        "TT_SOURCE",
    ] {
        command.env_remove(name);
    }
    command
        .current_dir(root)
        .args(args)
        .env("HOME", root.join("home"))
        .output()
        .expect("tt must run")
}

fn seed_done(root: &Path, id: &str) {
    let doc = CardDoc {
        meta: CardMeta {
            id: id.to_owned(),
            title: "work".to_owned(),
            state: CardState::Done,
            owner: Some("hermes".to_owned()),
            claimed_at: None,
            attempts: 1,
            blocked_on: None,
            blocked_reason: None,
            depends_on: Vec::new(),
            verified_at: None,
            reviewed_by: None,
            reviewed_at: None,
            reviewed_version: None,
            evidence: None,
            created: "2026-12-10T11:00:00Z".to_owned(),
        },
        body: "prose".to_owned(),
    };
    std::fs::write(
        root.join(format!("trailchart/demo/cards/{id}.md")),
        doc.render().unwrap(),
    )
    .unwrap();
}

#[test]
fn file_mode_review_annotates_rejects_and_refuses_by_name() {
    let root = temp_repo();
    seed_done(&root, "demo-0001");
    seed_done(&root, "demo-0002");
    let card = root.join("trailchart/demo/cards/demo-0001.md");

    let owner = file_tt(
        &root,
        &[
            "--project",
            "demo",
            "review",
            "demo-0001",
            "--as",
            "hermes",
            "--evidence",
            "ran: tests",
        ],
    );
    assert_eq!(owner.status.code(), Some(4), "{owner:?}");
    let stderr = String::from_utf8_lossy(&owner.stderr);
    assert!(
        stderr.contains("agent 'hermes'") && stderr.contains("owned by agent 'hermes'"),
        "{stderr}"
    );

    let empty = file_tt(
        &root,
        &[
            "--project",
            "demo",
            "review",
            "demo-0001",
            "--as",
            "opencode",
        ],
    );
    assert_eq!(empty.status.code(), Some(1), "{empty:?}");

    ok(
        &file_tt(
            &root,
            &[
                "--project",
                "demo",
                "review",
                "demo-0001",
                "--as",
                "opencode",
                "--evidence",
                "ran: cargo test; read: diff; not checked: e2e",
            ],
        ),
        "file review",
    );
    let text = std::fs::read_to_string(&card).unwrap();
    assert!(text.contains("state = \"done\""), "{text}");
    assert!(text.contains("reviewed_by = \"opencode\""), "{text}");
    assert!(text.contains("reviewed_version = 1"), "{text}");
    assert!(text.contains("not checked: e2e"), "{text}");

    ok(
        &file_tt(
            &root,
            &[
                "--project",
                "demo",
                "review",
                "demo-0002",
                "--as",
                "opencode",
                "--reject",
                "--reason",
                "the test was skipped",
            ],
        ),
        "file reject",
    );
    let rejected =
        std::fs::read_to_string(root.join("trailchart/demo/cards/demo-0002.md")).unwrap();
    assert!(rejected.contains("state = \"in_progress\""), "{rejected}");
    assert!(rejected.contains("owner = \"hermes\""), "{rejected}");
    assert!(!rejected.contains("reviewed_by"), "{rejected}");

    // A later transition voids the review in the file too.
    ok(
        &file_tt(&root, &["--project", "demo", "verify", "demo-0001"]),
        "verify",
    );
    let text = std::fs::read_to_string(&card).unwrap();
    assert!(text.contains("verified_at = \""));
    assert!(
        text.contains("reviewed_by"),
        "the file keeps the reviewer an acceptance leaned on: {text}"
    );
}

#[cfg(feature = "server")]
#[tokio::test]
async fn server_agent_review_works_while_verify_stays_agent_forbidden() {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use serde_json::{Value, json};
    use tower::ServiceExt;
    use trailchart::server::{App, router};
    use trailchart::store::Scope;

    let mut store = Store::open_in_memory().unwrap();
    let hermes = store.add_token("hermes", Scope::Agent, None, T0).unwrap();
    let opencode = store.add_token("opencode", Scope::Agent, None, T0).unwrap();
    let app = router(App::new(store));

    async fn call(
        router: axum::Router,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method("POST")
            .uri(path)
            .header("authorization", format!("Bearer {token}"));
        let request = match body {
            Some(body) => builder
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
            None => {
                builder = builder.header("content-type", "application/json");
                builder.body(Body::from("null")).unwrap()
            }
        };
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

    let (status, _) = call(
        app.clone(),
        "/api/v1/cards",
        &hermes,
        Some(json!({ "id": "demo-1", "title": "work" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for (path, body) in [
        (
            "/api/v1/cards/demo-1/commands",
            json!({ "kind": "claim", "expected_version": 1, "event_id": "c1", "lease": 600 }),
        ),
        (
            "/api/v1/cards/demo-1/commands",
            json!({ "kind": "done", "expected_version": 2, "event_id": "d1", "reason": "finished" }),
        ),
    ] {
        let (status, response) = call(app.clone(), path, &hermes, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{response}");
    }

    let (status, reviewed) = call(
        app.clone(),
        "/api/v1/cards/demo-1/review",
        &opencode,
        Some(json!({
            "expected_version": 3,
            "evidence": "ran: tests; read: diff; not checked: e2e",
            "event_id": "r1"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reviewed}");
    assert_eq!(reviewed["card"]["state"], "done");
    assert_eq!(reviewed["card"]["reviewed_by"], "opencode");
    assert_eq!(reviewed["card"]["reviewed_version"], 3);
    assert_eq!(reviewed["event"]["kind"], "reviewed");

    // The agent token still cannot verify: exit-equivalent 403.
    let (status, refused) = call(
        app.clone(),
        "/api/v1/cards/demo-1/commands",
        &opencode,
        Some(json!({ "kind": "verify", "expected_version": 3, "event_id": "v1" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, rejected) = call(
        app,
        "/api/v1/cards/demo-1/review",
        &opencode,
        Some(json!({
            "expected_version": 3,
            "reject": true,
            "reason": "the test was skipped",
            "event_id": "rj1"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rejected}");
    assert_eq!(rejected["card"]["state"], "in_progress");
    assert_eq!(rejected["event"]["kind"], "reopened");
    assert_eq!(rejected["event"]["reason"], "the test was skipped");
}
