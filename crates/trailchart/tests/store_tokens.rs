//! Tokens: which project they are confined to, and revoking one by its handle.

use std::collections::BTreeMap;
use std::path::PathBuf;

use trailchart::store::{Scope, Store, StoreError, handle, hash_token};

const T0: i64 = 1_700_000_000;

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trailchart-token-{}", uuid::Uuid::new_v4()));
    dir.join("board.db")
}

fn bound_board() -> Store {
    let mut store = Store::open_in_memory().unwrap();
    store.create_project("alpha", None, T0).unwrap();
    store.create_project("beta", None, T0).unwrap();
    store
        .create("beta", "beta-1", "Lives in beta", None, T0)
        .unwrap();
    store
}

#[test]
fn a_bound_agent_token_is_confined_to_its_project() {
    let mut store = bound_board();
    let token = store
        .add_token("hermes", Scope::Agent, Some("alpha"), T0)
        .unwrap();

    let me = store.authenticate(&token).unwrap().expect("live token");
    assert_eq!(me.bound_project(), Some("alpha"));
    assert!(me.allows_project("alpha"));
    assert!(
        !me.allows_project("beta"),
        "an agent token for alpha must not reach a card in beta"
    );
}

#[test]
fn a_human_token_spans_every_project() {
    let mut store = bound_board();
    let token = store.add_token("human", Scope::Human, None, T0).unwrap();
    let referee = store.authenticate(&token).unwrap().expect("live token");
    assert_eq!(referee.bound_project(), None);
    assert!(referee.allows_project("alpha"));
    assert!(referee.allows_project("beta"));

    // Binding a human token is a misunderstanding, not a weaker restriction.
    let err = store
        .add_token("human", Scope::Human, Some("alpha"), T0)
        .unwrap_err();
    assert!(err.to_string().contains("spans every project"), "{err}");
}

#[test]
fn a_token_minted_before_the_column_still_works_and_spans_the_board() {
    let path = temp_db();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let token = "tt_legacy0123456789abcdef";
    {
        // A board exactly as schema 3 left it: no tokens.project column, and the
        // token the operator has been using all along.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../src/store/schema.sql"))
            .unwrap();
        conn.execute_batch(include_str!("../src/store/migrations/002_projects.sql"))
            .unwrap();
        conn.execute_batch(include_str!(
            "../src/store/migrations/003_created_events.sql"
        ))
        .unwrap();
        conn.execute(
            "INSERT INTO tokens (token_hash, agent, scope, created_at)
             VALUES (?1, 'hermes', 'agent', ?2)",
            rusqlite::params![hash_token(token), T0],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
    }

    let store = Store::open(&path).unwrap();
    let me = store
        .authenticate(token)
        .unwrap()
        .expect("still authenticates");
    assert_eq!(me.bound_project(), None, "legacy tokens are unbound");
    assert!(me.allows_project("beta"));
    let rows = store.tokens().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].handle, handle(&hash_token(token)));
    assert_eq!(rows[0].project, None);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn one_handle_revokes_one_token() {
    let mut store = Store::open_in_memory().unwrap();
    let first = store.add_token("hermes", Scope::Agent, None, T0).unwrap();
    let second = store.add_token("hermes", Scope::Agent, None, T0).unwrap();
    let target = handle(&hash_token(&first));
    assert!(
        store
            .tokens()
            .unwrap()
            .iter()
            .any(|row| row.handle == target),
        "`token ls` prints the handle the revoke takes"
    );

    assert_eq!(store.revoke_token_by_handle(&target, T0 + 1).unwrap(), 1);
    assert!(store.authenticate(&first).unwrap().is_none());
    assert!(
        store.authenticate(&second).unwrap().is_some(),
        "the agent's other token keeps working: that is the whole point"
    );

    // Revoking again does nothing, and says so by counting zero rather than by
    // failing: a retried revoke must not look like an outage.
    assert_eq!(store.revoke_token_by_handle(&target, T0 + 2).unwrap(), 0);
    assert!(store.authenticate(&second).unwrap().is_some());
}

#[test]
fn an_ambiguous_handle_is_refused_with_the_count() {
    let mut store = Store::open_in_memory().unwrap();
    for _ in 0..40 {
        store.add_token("hermes", Scope::Agent, None, T0).unwrap();
    }
    let rows = store.tokens().unwrap();
    // Forty rows over sixteen first characters: one bucket holds at least three.
    let mut buckets: BTreeMap<String, usize> = BTreeMap::new();
    for row in &rows {
        *buckets.entry(row.handle[..1].to_owned()).or_insert(0) += 1;
    }
    let (prefix, count) = buckets
        .iter()
        .find(|(_, count)| **count >= 2)
        .expect("a shared prefix");

    let err = store.revoke_token_by_handle(prefix, T0 + 1).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!("token handle '{prefix}' matches {count} tokens; use more characters")
    );
    // A refused guess revokes nothing at all.
    assert!(store.tokens().unwrap().iter().all(|row| row.active));
}

#[test]
fn a_handle_that_names_nothing_is_an_error() {
    let mut store = Store::open_in_memory().unwrap();
    store.add_token("hermes", Scope::Agent, None, T0).unwrap();
    match store.revoke_token_by_handle("deadbeef", T0) {
        Err(StoreError::NoToken(handle)) => assert_eq!(handle, "deadbeef"),
        other => panic!("expected no-token, got {other:?}"),
    }
    // Not hex at all: a usage error, before any row is touched.
    let err = store.revoke_token_by_handle("not-hex!", T0).unwrap_err();
    assert!(err.to_string().contains("is not a token handle"), "{err}");
}

#[test]
fn minting_refuses_a_project_that_does_not_exist() {
    let mut store = bound_board();
    let err = store
        .add_token("hermes", Scope::Agent, Some("ghost"), T0)
        .unwrap_err();
    assert_eq!(err.to_string(), "no project 'ghost'");
    assert!(store.tokens().unwrap().is_empty());
}
