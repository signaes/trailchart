//! `tt token`: a handle names one row, and revocation names one row or an agent.

use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;
use trailchart::store::{handle, hash_token};

fn tt() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tt"));
    // The developer's own board lives in the environment; these tests use a
    // scratch database and must not be redirected to it.
    for name in [
        "TT_SERVER",
        "TT_TOKEN",
        "TT_PROJECT",
        "TT_AGENT",
        "TT_DB",
        "TT_EVENT_ID",
    ] {
        command.env_remove(name);
    }
    command
}

fn temp_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trailchart-cli-token-{}", uuid::Uuid::new_v4()));
    dir.join("board.db")
}

fn run(db: &PathBuf, args: &[&str]) -> Output {
    tt().args(args)
        .arg("--db")
        .arg(db)
        .output()
        .expect("tt must run")
}

/// Mint a token and return it, the way an operator bootstraps one.
fn mint(db: &PathBuf, args: &[&str]) -> String {
    let output = run(db, args);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn listed(db: &PathBuf) -> Vec<Value> {
    let output = run(db, &["token", "ls", "--json"]);
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).expect("token ls --json is a list")
}

fn row<'a>(rows: &'a [Value], wanted: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["handle"] == wanted)
        .expect("the handle is listed")
}

#[test]
fn revoke_names_exactly_one_target() {
    let db = temp_db();
    // Neither flag: no target, and no guess.
    let neither = run(&db, &["token", "revoke"]);
    assert_eq!(neither.status.code(), Some(1), "{neither:?}");
    let text = String::from_utf8(neither.stderr).unwrap();
    assert!(text.contains("--id"), "{text}");

    // Both flags: the usage error comes from the parser.
    let both = run(
        &db,
        &["token", "revoke", "--id", "abcdef12", "--agent", "hermes"],
    );
    assert_eq!(both.status.code(), Some(1), "{both:?}");
}

#[test]
fn a_handle_revokes_one_token_and_leaves_the_other() {
    let db = temp_db();
    let first = mint(&db, &["token", "add", "hermes"]);
    let second = mint(&db, &["token", "add", "hermes"]);
    let (mine, other) = (handle(&hash_token(&first)), handle(&hash_token(&second)));
    assert_eq!(mine.len(), 8, "a handle is eight characters");

    let revoked = run(&db, &["token", "revoke", "--id", &mine]);
    assert!(revoked.status.success(), "{revoked:?}");
    assert!(
        String::from_utf8(revoked.stdout)
            .unwrap()
            .contains(&format!("revoked token {mine}"))
    );

    let rows = listed(&db);
    assert_eq!(row(&rows, &mine)["active"], false);
    assert_eq!(
        row(&rows, &other)["active"],
        true,
        "one leaked token must not force rotating the others"
    );

    // Revoking the same handle again is a no-op that still succeeds.
    let again = run(&db, &["token", "revoke", "--id", &mine]);
    assert!(again.status.success(), "{again:?}");
    assert!(
        String::from_utf8(again.stdout)
            .unwrap()
            .contains("already revoked")
    );
}

#[test]
fn the_listing_says_the_handle_is_not_a_secret() {
    let db = temp_db();
    let project = run(&db, &["project", "new", "alpha"]);
    assert!(project.status.success(), "{project:?}");
    mint(&db, &["token", "add", "hermes", "--project", "alpha"]);
    let output = run(&db, &["token", "ls"]);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("HANDLE"), "{text}");
    assert!(
        text.to_lowercase().contains("not a secret"),
        "the handle must not look like a credential: {text}"
    );
    assert!(text.contains("alpha"), "{text}");
    assert!(text.contains("live"), "{text}");
}

#[test]
fn a_token_can_be_bound_to_a_project() {
    let db = temp_db();
    let project = run(&db, &["project", "new", "alpha"]);
    assert!(project.status.success(), "{project:?}");

    mint(&db, &["token", "add", "hermes", "--project", "alpha"]);
    let rows = listed(&db);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["project"], "alpha");

    // A human spans every project, so binding one is refused, not recorded.
    let refused = run(
        &db,
        &[
            "token",
            "add",
            "human",
            "--scope",
            "human",
            "--project",
            "alpha",
        ],
    );
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(
        String::from_utf8(refused.stderr)
            .unwrap()
            .contains("spans every project")
    );
}
