//! Store-level tests: persistence, concurrency, idempotency, tokens.

use std::path::PathBuf;

use trailchart::state::{Actor, BlockedOn, Command};
use trailchart::store::{DEFAULT_PROJECT, Scope, Store, StoreError};

const T0: i64 = 1_700_000_000;

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trailchart-test-{}", uuid::Uuid::new_v4()));
    dir.join("board.db")
}

fn hermes() -> Actor {
    Actor::Agent(trailchart::state::AgentId::parse("hermes").unwrap())
}

#[test]
fn create_get_and_duplicate() {
    let mut store = Store::open_in_memory().unwrap();
    let view = store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();
    assert_eq!(view.state, "idle");
    assert_eq!(view.version, 1);
    assert_eq!(store.get("demo-1").unwrap().unwrap().title, "Fix rounding");
    assert!(store.get("nope").unwrap().is_none());

    match store.create(DEFAULT_PROJECT, "demo-1", "Again", None, T0) {
        Err(StoreError::Duplicate(what)) => assert_eq!(what, "card 'demo-1'"),
        other => panic!("expected duplicate, got {other:?}"),
    }
}

#[test]
fn lifecycle_survives_reopen() {
    let path = temp_db();
    {
        let mut store = Store::open(&path).unwrap();
        store
            .create(
                DEFAULT_PROJECT,
                "demo-1",
                "Fix rounding",
                Some("details"),
                T0,
            )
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
    store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();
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
    store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();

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
    // A replay adds nothing: one creation, one claim.
    assert_eq!(
        store.events(Some("demo-1"), None, None, 10).unwrap().len(),
        2
    );
}

#[test]
fn settle_reclaims_without_counting_an_attempt() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();
    store
        .apply("demo-1", &hermes(), &Command::claim(60, 1), "e1", T0)
        .unwrap();

    assert!(store.settle(None, T0 + 59).unwrap().is_empty());
    let events = store.settle(None, T0 + 60).unwrap();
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
    store
        .create(DEFAULT_PROJECT, "a-idle", "Idle one", None, T0)
        .unwrap();
    store
        .create(DEFAULT_PROJECT, "b-running", "Running", None, T0)
        .unwrap();
    store
        .create(DEFAULT_PROJECT, "c-blocked", "Blocked", None, T0)
        .unwrap();
    store
        .create(DEFAULT_PROJECT, "d-review", "Review", None, T0)
        .unwrap();
    store
        .create(DEFAULT_PROJECT, "e-done", "Done", None, T0)
        .unwrap();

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

    let board = store.board(None, T0).unwrap();
    assert_eq!(board.needs_you.len(), 1);
    assert_eq!(board.needs_you[0].id, "c-blocked");
    assert_eq!(board.review.len(), 1);
    assert_eq!(board.review[0].id, "d-review");
    assert_eq!(board.idle.len(), 1);
    assert_eq!(board.in_progress.len(), 1);
    assert_eq!(board.done.len(), 1);

    // Late enough that the running claim looks abandoned.
    let late = store.board(None, T0 + 601).unwrap();
    assert_eq!(late.off_trail.len(), 1);
    assert_eq!(late.off_trail[0].id, "b-running");
    assert!(late.in_progress.is_empty());
}

#[test]
fn agents_cannot_accept_their_own_work() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();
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
    let token = store.add_token("hermes", Scope::Agent, None, T0).unwrap();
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
    store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();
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

    let events = store.events(Some("demo-1"), None, None, 10).unwrap();
    // The history opens with the creation, not with the first claim.
    let kinds: Vec<&str> = events.iter().map(|event| event.kind.as_str()).collect();
    assert_eq!(kinds, vec!["released", "claimed", "created"]);
}

#[test]
fn events_can_be_narrowed_by_actor_and_instant() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .create(DEFAULT_PROJECT, "demo-1", "Fix rounding", None, T0)
        .unwrap();
    store
        .apply("demo-1", &hermes(), &Command::claim(600, 1), "e1", T0 + 10)
        .unwrap();
    store
        .apply(
            "demo-1",
            &Actor::Human,
            &Command::force_release("wrong agent", 2),
            "e2",
            T0 + 100,
        )
        .unwrap();

    // Every record, newest first: creation plus two transitions.
    assert_eq!(store.events(None, None, None, 0).unwrap().len(), 3);
    // One actor: the human's override only.
    let human = store.events(None, Some("human"), None, 0).unwrap();
    assert_eq!(human.len(), 1);
    assert_eq!(human[0].kind.as_str(), "force_released");
    // Since an instant, inclusive.
    assert_eq!(
        store.events(None, None, Some(T0 + 100), 0).unwrap().len(),
        1
    );
    // Zero means every row, whatever the table holds.
    assert_eq!(store.events(None, None, None, 0).unwrap().len(), 3);
    // Every stored event carries its own identifier, and newer means larger:
    // that is what makes one transition citable on its own.
    let all = store.events(None, None, None, 0).unwrap();
    let (newest, oldest) = (all[0].seq.expect("stored"), all[1].seq.expect("stored"));
    assert!(newest > oldest, "{newest} should be after {oldest}");
}

#[test]
fn cards_land_in_their_project_and_reads_can_be_narrowed() {
    let mut store = Store::open_in_memory().unwrap();
    store.create_project("demo", Some("Demo"), T0).unwrap();
    store.create("demo", "demo-1", "Ship it", None, T0).unwrap();
    store
        .create(DEFAULT_PROJECT, "misc-1", "Loose end", None, T0)
        .unwrap();

    assert_eq!(store.get("demo-1").unwrap().unwrap().project, "demo");
    let narrowed: Vec<String> = store
        .all(Some("demo"))
        .unwrap()
        .into_iter()
        .map(|card| card.id)
        .collect();
    assert_eq!(narrowed, vec!["demo-1"]);
    assert_eq!(store.all(None).unwrap().len(), 2);

    let counts: Vec<(String, u32)> = store
        .projects()
        .unwrap()
        .into_iter()
        .map(|p| (p.slug, p.cards))
        .collect();
    assert_eq!(
        counts,
        vec![("demo".to_owned(), 1), (DEFAULT_PROJECT.to_owned(), 1)]
    );
}

#[test]
fn a_card_cannot_land_in_a_project_that_does_not_exist() {
    let mut store = Store::open_in_memory().unwrap();
    let err = store.create("nope", "x-1", "Title", None, T0).unwrap_err();
    assert_eq!(err.to_string(), "no project 'nope'");
    // A typo must not fork the board.
    assert!(store.projects().unwrap().iter().all(|p| p.slug != "nope"));
}

#[test]
fn project_names_follow_card_id_rules_and_are_unique() {
    let mut store = Store::open_in_memory().unwrap();
    assert!(store.create_project("Not A Slug", None, T0).is_err());
    store.create_project("demo", None, T0).unwrap();
    let err = store.create_project("demo", None, T0).unwrap_err();
    assert_eq!(err.to_string(), "project 'demo' already exists");
}

#[test]
fn settle_only_touches_the_project_it_is_given() {
    let mut store = Store::open_in_memory().unwrap();
    store.create_project("demo", None, T0).unwrap();
    store.create("demo", "demo-1", "One", None, T0).unwrap();
    store
        .create(DEFAULT_PROJECT, "misc-1", "Two", None, T0)
        .unwrap();
    for id in ["demo-1", "misc-1"] {
        store
            .apply(id, &hermes(), &Command::claim(600, 1), id, T0)
            .unwrap();
    }

    let settled = store.settle(Some("demo"), T0 + 601).unwrap();
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0].card.as_str(), "demo-1");
    assert_eq!(store.get("demo-1").unwrap().unwrap().state, "idle");
    assert_eq!(
        store.get("misc-1").unwrap().unwrap().state,
        "in_progress",
        "the other project keeps its claim"
    );
}

#[test]
fn a_database_from_before_projects_upgrades_and_keeps_its_cards() {
    let path = temp_db();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    {
        // A board exactly as the previous build left it: schema applied, one
        // card, schema version 1.
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("../src/store/schema.sql"))
            .unwrap();
        conn.execute(
            "INSERT INTO cards (id, title, state, attempts, reopens, version, created_at, updated_at)
             VALUES ('old-1', 'Old card', 'idle', 0, 0, 1, ?1, ?1)",
            [T0],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
    }

    let store = Store::open(&path).unwrap();
    let card = store.get("old-1").unwrap().expect("the card survived");
    assert_eq!(card.project, DEFAULT_PROJECT);
    assert_eq!(store.projects().unwrap().len(), 1);

    let conn = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 6, "the upgrade was recorded");

    // The upgrade backfilled a creation record, so an old card's history starts
    // at the beginning too rather than at its first transition.
    let events = store.events(Some("old-1"), None, None, 0).unwrap();
    let last = events.last().expect("a creation record");
    assert_eq!(last.kind.as_str(), "created");
    assert_eq!(last.actor, "system");
    assert_eq!(last.at, card.created_at);
    assert_eq!(last.version, 0);
}
