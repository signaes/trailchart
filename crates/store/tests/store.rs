//! Store-level tests: persistence, concurrency, idempotency, tokens.

use std::path::PathBuf;

use trailchart_state::{Actor, BlockedOn, Command};
use trailchart_store::{Scope, Store, StoreError};

const T0: i64 = 1_700_000_000;

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trailchart-test-{}", uuid::Uuid::new_v4()));
    dir.join("board.db")
}

fn hermes() -> Actor {
    Actor::Agent(trailchart_state::AgentId::parse("hermes").unwrap())
}

#[test]
fn create_get_and_duplicate() {
    let mut store = Store::open_in_memory().unwrap();
    let view = store.create("demo-1", "Fix rounding", None, T0).unwrap();
    assert_eq!(view.state, "idle");
    assert_eq!(view.version, 1);
    assert_eq!(store.get("demo-1").unwrap().unwrap().title, "Fix rounding");
    assert!(store.get("nope").unwrap().is_none());

    match store.create("demo-1", "Again", None, T0) {
        Err(StoreError::Duplicate(id)) => assert_eq!(id, "demo-1"),
        other => panic!("expected duplicate, got {other:?}"),
    }
}

#[test]
fn lifecycle_survives_reopen() {
    let path = temp_db();
    {
        let mut store = Store::open(&path).unwrap();
        store
            .create("demo-1", "Fix rounding", Some("details"), T0)
            .unwrap();
        let claim = store
            .apply("demo-1", &hermes(), &Command::claim(600, 1), "e1", T0)
            .unwrap();
        assert_eq!(claim.card.state, "in_progress");
        let done = store
            .apply(
                "demo-1",
                &hermes(),
                &Command::done(Some("green"), 2),
                "e2",
                T0 + 10,
            )
            .unwrap();
        assert_eq!(done.card.state, "done");
    }

    let store = Store::open(&path).unwrap();
    let view = store.get("demo-1").unwrap().unwrap();
    assert_eq!(view.state, "done");
    assert_eq!(view.version, 3);
    assert_eq!(view.attempts, 1);
    assert_eq!(
        view.verified_at, None,
        "agents cannot accept their own work"
    );
    assert_eq!(view.body.as_deref(), Some("details"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn stale_versions_are_refused() {
    let mut store = Store::open_in_memory().unwrap();
    store.create("demo-1", "Fix rounding", None, T0).unwrap();
    store
        .apply("demo-1", &hermes(), &Command::claim(600, 1), "e1", T0)
        .unwrap();

    let stale = store.apply("demo-1", &hermes(), &Command::done(None, 1), "e2", T0 + 1);
    match stale {
        Err(StoreError::Conflict { expected, actual }) => {
            assert_eq!(expected, 1);
            assert_eq!(actual, 2);
        }
        other => panic!("expected conflict, got {other:?}"),
    }

    // Whatever was accepted before is still intact.
    assert_eq!(store.get("demo-1").unwrap().unwrap().state, "in_progress");
}

#[test]
fn replaying_an_event_id_is_a_no_op() {
    let mut store = Store::open_in_memory().unwrap();
    store.create("demo-1", "Fix rounding", None, T0).unwrap();

    let first = store
        .apply(
            "demo-1",
            &hermes(),
            &Command::claim(600, 1),
            "same-event",
            T0,
        )
        .unwrap();
    let again = store
        .apply(
            "demo-1",
            &hermes(),
            &Command::claim(600, 1),
            "same-event",
            T0 + 30,
        )
        .unwrap();

    assert!(!first.replayed);
    assert!(again.replayed);
    assert_eq!(again.card.version, first.card.version);
    assert_eq!(again.card.attempts, 1);
    assert_eq!(store.events(Some("demo-1"), 10).unwrap().len(), 1);
}

#[test]
fn settle_reclaims_without_counting_an_attempt() {
    let mut store = Store::open_in_memory().unwrap();
    store.create("demo-1", "Fix rounding", None, T0).unwrap();
    store
        .apply("demo-1", &hermes(), &Command::claim(60, 1), "e1", T0)
        .unwrap();

    assert!(store.settle(T0 + 59).unwrap().is_empty());
    let events = store.settle(T0 + 60).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind.as_str(), "lease_expired");
    assert_eq!(events[0].actor, "system");

    let view = store.get("demo-1").unwrap().unwrap();
    assert_eq!(view.state, "idle");
    assert_eq!(view.attempts, 1, "the dead agent did claim once");
    assert_eq!(view.version, 3);
    assert!(view.owner.is_none());
}

#[test]
fn board_buckets_by_what_needs_attention() {
    let mut store = Store::open_in_memory().unwrap();
    store.create("a-idle", "Idle one", None, T0).unwrap();
    store.create("b-running", "Running", None, T0).unwrap();
    store.create("c-blocked", "Blocked", None, T0).unwrap();
    store.create("d-review", "Review", None, T0).unwrap();
    store.create("e-done", "Done", None, T0).unwrap();

    store
        .apply("b-running", &hermes(), &Command::claim(600, 1), "e1", T0)
        .unwrap();
    store
        .apply(
            "c-blocked",
            &Actor::Human,
            &Command::block(BlockedOn::Human, "need a key", None, 1),
            "e2",
            T0,
        )
        .unwrap();
    store
        .apply("d-review", &hermes(), &Command::claim(600, 1), "e3", T0)
        .unwrap();
    store
        .apply("d-review", &hermes(), &Command::done(None, 2), "e4", T0)
        .unwrap();
    store
        .apply("e-done", &hermes(), &Command::claim(600, 1), "e5", T0)
        .unwrap();
    store
        .apply("e-done", &hermes(), &Command::done(None, 2), "e6", T0)
        .unwrap();
    store
        .apply("e-done", &Actor::Human, &Command::verify(3), "e7", T0)
        .unwrap();

    let board = store.board(T0).unwrap();
    assert_eq!(board.needs_you.len(), 1);
    assert_eq!(board.needs_you[0].id, "c-blocked");
    assert_eq!(board.review.len(), 1);
    assert_eq!(board.review[0].id, "d-review");
    assert_eq!(board.idle.len(), 1);
    assert_eq!(board.in_progress.len(), 1);
    assert_eq!(board.done.len(), 1);

    // Late enough that the running claim looks abandoned.
    let late = store.board(T0 + 601).unwrap();
    assert_eq!(late.off_trail.len(), 1);
    assert_eq!(late.off_trail[0].id, "b-running");
    assert!(late.in_progress.is_empty());
}

#[test]
fn agents_cannot_accept_their_own_work() {
    let mut store = Store::open_in_memory().unwrap();
    store.create("demo-1", "Fix rounding", None, T0).unwrap();
    store
        .apply("demo-1", &hermes(), &Command::claim(600, 1), "e1", T0)
        .unwrap();
    store
        .apply("demo-1", &hermes(), &Command::done(None, 2), "e2", T0)
        .unwrap();
    let refused = store.apply("demo-1", &hermes(), &Command::verify(3), "e3", T0);
    match refused {
        Err(StoreError::Rejected(e)) => assert!(e.to_string().contains("human-only")),
        other => panic!("expected rejection, got {other:?}"),
    }
}

#[test]
fn tokens_authenticate_and_revoke() {
    let mut store = Store::open_in_memory().unwrap();
    let token = store.add_token("hermes", Scope::Agent, T0).unwrap();
    assert!(token.starts_with("tt_"));

    let identity = store.authenticate(&token).unwrap().unwrap();
    assert_eq!(identity.scope, Scope::Agent);
    assert_eq!(identity.actor.label(), "agent:hermes");

    assert!(store.authenticate("tt_nope").unwrap().is_none());

    let listed = store.tokens().unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].active);
    assert_eq!(listed[0].agent, "hermes");

    assert_eq!(store.revoke_token("hermes", T0 + 10).unwrap(), 1);
    assert!(store.authenticate(&token).unwrap().is_none());
    assert!(!store.tokens().unwrap()[0].active);
}

#[test]
fn events_come_back_newest_first() {
    let mut store = Store::open_in_memory().unwrap();
    store.create("demo-1", "Fix rounding", None, T0).unwrap();
    store
        .apply("demo-1", &hermes(), &Command::claim(600, 1), "e1", T0)
        .unwrap();
    store
        .apply(
            "demo-1",
            &hermes(),
            &Command::release(None, 2),
            "e2",
            T0 + 1,
        )
        .unwrap();

    let events = store.events(Some("demo-1"), 10).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind.as_str(), "released");
    assert_eq!(events[1].kind.as_str(), "claimed");
}
