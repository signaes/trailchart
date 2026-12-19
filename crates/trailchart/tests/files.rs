//! `--source files`: the card files are the board, with no database and no
//! server in reach. These tests run the real binary and then read the bytes on
//! disk, because the file is the only record there is.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use trailchart::protocol::{BoardFile, CardDoc, CardMeta};
use trailchart::state::CardState;

fn temp_repo() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("trailchart-source-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(root.join("trailchart/demo/cards")).unwrap();
    // A home of its own, so the default database path is somewhere this test can
    // look: file mode must never create one there.
    std::fs::create_dir_all(root.join("home")).unwrap();
    let board = BoardFile::new("demo", "Demo");
    std::fs::write(
        root.join("trailchart/demo/board.toml"),
        board.render().unwrap(),
    )
    .unwrap();
    root
}

fn seed(root: &Path, id: &str) {
    let doc = CardDoc {
        meta: CardMeta {
            id: id.to_owned(),
            title: format!("work for {id}"),
            state: CardState::Idle,
            owner: None,
            claimed_at: None,
            attempts: 0,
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
        body: "A card that lives in a file.".to_owned(),
    };
    std::fs::write(
        root.join(format!("trailchart/demo/cards/{id}.md")),
        doc.render().unwrap(),
    )
    .unwrap();
}

/// Run `tt` in the repository with the flag, and a home whose default database
/// path must stay untouched: file mode opens nothing.
fn tt(root: &Path, args: &[&str]) -> Output {
    let mut process = Command::new(env!("CARGO_BIN_EXE_tt"));
    process
        .current_dir(root)
        .args(args)
        .env("HOME", root.join("home"))
        .env_remove("XDG_DATA_HOME")
        .env_remove("TT_DB")
        .env_remove("TT_SERVER")
        .env_remove("TT_TOKEN")
        .env_remove("TT_PROJECT")
        .env_remove("TT_SOURCE")
        .env_remove("TT_AGENT");
    process.output().expect("tt must run")
}

/// The database `tt` would have opened had the flag not decided otherwise.
fn default_db(root: &Path) -> PathBuf {
    root.join("home/.local/share/trailchart/trailchart.db")
}

fn bytes(root: &Path, id: &str) -> String {
    std::fs::read_to_string(root.join(format!("trailchart/demo/cards/{id}.md"))).unwrap()
}

fn assert_ok(output: &Output, what: &str) {
    assert!(
        output.status.success(),
        "{what} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn claim_done_and_reopen_are_written_into_the_file() {
    let root = temp_repo();
    seed(&root, "demo-0001");

    let claimed = tt(
        &root,
        &[
            "--source",
            "files",
            "--project",
            "demo",
            "claim",
            "demo-0001",
            "--as",
            "hermes",
        ],
    );
    assert_ok(&claimed, "claim");
    let text = bytes(&root, "demo-0001");
    assert!(text.contains("state = \"in_progress\""), "{text}");
    assert!(text.contains("owner = \"hermes\""), "{text}");
    assert!(text.contains("claimed_at = \""), "{text}");
    assert!(
        text.contains("A card that lives in a file."),
        "the prose stays"
    );

    // `TT_SOURCE` is the flag by another name.
    let done = Command::new(env!("CARGO_BIN_EXE_tt"))
        .current_dir(&root)
        .args([
            "--project",
            "demo",
            "done",
            "demo-0001",
            "--as",
            "hermes",
            "--reason",
            "tests green",
        ])
        .env("TT_SOURCE", "files")
        .env("HOME", root.join("home"))
        .env_remove("XDG_DATA_HOME")
        .env_remove("TT_DB")
        .env_remove("TT_SERVER")
        .env_remove("TT_TOKEN")
        .env_remove("TT_PROJECT")
        .output()
        .unwrap();
    assert_ok(&done, "done via TT_SOURCE");
    let text = bytes(&root, "demo-0001");
    assert!(text.contains("state = \"done\""), "{text}");
    assert!(!text.contains("claimed_at"), "done is not a claim: {text}");
    assert!(
        text.contains("## Done evidence\n\ntests green"),
        "the close reason is in the file: {text}"
    );

    let reopened = tt(
        &root,
        &[
            "--source",
            "files",
            "--project",
            "demo",
            "reopen",
            "demo-0001",
            "--reason",
            "not enough evidence",
        ],
    );
    assert_ok(&reopened, "reopen");
    let text = bytes(&root, "demo-0001");
    assert!(text.contains("state = \"idle\""), "{text}");
    assert!(!text.contains("owner"), "{text}");

    // Not one byte of a database was created on the way.
    assert!(!default_db(&root).exists(), "file mode opened a database");
}

#[test]
fn two_processes_racing_one_claim_produce_one_winner() {
    let root = temp_repo();
    seed(&root, "demo-0001");

    let start = |agent: &'static str| {
        Command::new(env!("CARGO_BIN_EXE_tt"))
            .current_dir(&root)
            .args([
                "--source",
                "files",
                "--project",
                "demo",
                "claim",
                "demo-0001",
                "--as",
                agent,
            ])
            .env("HOME", root.join("home"))
            .env_remove("XDG_DATA_HOME")
            .env_remove("TT_DB")
            .env_remove("TT_SERVER")
            .env_remove("TT_TOKEN")
            .env_remove("TT_PROJECT")
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let first = start("hermes");
    let second = start("opencode");
    let first = first.wait_with_output().unwrap();
    let second = second.wait_with_output().unwrap();

    let winners = [&first, &second]
        .into_iter()
        .filter(|output| output.status.success())
        .count();
    assert_eq!(
        winners,
        1,
        "exactly one claim may win; got {} (hermes: {:?}, opencode: {:?})",
        winners,
        first.status.code(),
        second.status.code()
    );
    let text = bytes(&root, "demo-0001");
    assert!(text.contains("state = \"in_progress\""), "{text}");
    assert_eq!(text.matches("owner = ").count(), 1, "{text}");
}

#[test]
fn new_allocates_above_the_highest_number_and_leaves_the_gap() {
    let root = temp_repo();
    seed(&root, "demo-0001");
    seed(&root, "demo-0007");

    let output = tt(
        &root,
        &[
            "--source",
            "files",
            "--project",
            "demo",
            "new",
            "--title",
            "the next one",
        ],
    );
    assert_ok(&output, "new");
    assert!(
        root.join("trailchart/demo/cards/demo-0008.md").is_file(),
        "new must allocate 0008, not 0002"
    );
    assert!(
        !root.join("trailchart/demo/cards/demo-0002.md").exists(),
        "a gap is never filled"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("demo-0008"),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn log_without_git_says_so_in_one_sentence() {
    let root = temp_repo();
    seed(&root, "demo-0001");

    let output = tt(
        &root,
        &["--source", "files", "--project", "demo", "log", "demo-0001"],
    );
    assert_eq!(output.status.code(), Some(4), "{:?}", output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("not inside a git repository"), "{stderr}");
    assert_eq!(
        stderr.lines().count(),
        1,
        "one sentence, not a stack: {stderr}"
    );
}

#[test]
fn what_needs_a_board_or_a_lease_is_refused_by_name() {
    let root = temp_repo();
    seed(&root, "demo-0001");

    let settle = tt(&root, &["--source", "files", "--project", "demo", "settle"]);
    assert_eq!(settle.status.code(), Some(4));
    assert!(
        String::from_utf8_lossy(&settle.stderr).contains("no leases"),
        "{}",
        String::from_utf8_lossy(&settle.stderr)
    );

    let events = tt(&root, &["--source", "files", "--project", "demo", "events"]);
    assert_eq!(events.status.code(), Some(4));
    assert!(
        String::from_utf8_lossy(&events.stderr).contains("no event log"),
        "{}",
        String::from_utf8_lossy(&events.stderr)
    );

    let export = tt(&root, &["--source", "files", "--project", "demo", "export"]);
    assert_eq!(export.status.code(), Some(4));
    assert!(
        String::from_utf8_lossy(&export.stderr).contains("the files are the board"),
        "{}",
        String::from_utf8_lossy(&export.stderr)
    );
}

#[test]
fn the_file_board_can_be_read_as_a_board() {
    let root = temp_repo();
    seed(&root, "demo-0001");
    let claimed = tt(
        &root,
        &[
            "--source",
            "files",
            "--project",
            "demo",
            "claim",
            "demo-0001",
            "--as",
            "hermes",
        ],
    );
    assert_ok(&claimed, "claim");

    let status = tt(
        &root,
        &["--source", "files", "--project", "demo", "status", "--json"],
    );
    assert_ok(&status, "status");
    let body = String::from_utf8_lossy(&status.stdout);
    assert!(body.contains("\"in_progress\""), "{body}");
    assert!(body.contains("demo-0001"), "{body}");

    let show = tt(
        &root,
        &[
            "--source",
            "files",
            "--project",
            "demo",
            "show",
            "demo-0001",
            "--json",
        ],
    );
    assert_ok(&show, "show");
    let body = String::from_utf8_lossy(&show.stdout);
    assert!(body.contains("\"state\": \"in_progress\""), "{body}");
    assert!(body.contains("\"owner\": \"hermes\""), "{body}");
    assert!(
        body.contains("\"version\": 1"),
        "a file has no version to show: {body}"
    );

    let doctor = tt(
        &root,
        &["--source", "files", "--project", "demo", "doctor", "--json"],
    );
    assert_ok(&doctor, "doctor");
    let body = String::from_utf8_lossy(&doctor.stdout);
    assert!(body.contains("repository files"), "{body}");
    assert!(body.contains("\"db\":null"), "{body}");
}
