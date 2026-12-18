//! The default source: no `--db`, no `--server`, no `--source` — and no `TT_*`
//! variable to lean on. The files are the board, and this file proves it two
//! ways the explicit-flag tests cannot: the state × verb table runs through the
//! binary with nothing selected, and this repository's own board reads the same
//! as it did under `--source files`.

use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use trailchart::protocol::{BoardFile, CardDoc, CardMeta, format_stamp};
use trailchart::state::{Actor, AgentId, BlockedOn, Card, CardId, CardState, Command};

const ID: &str = "demo-0001";

/// A repository with one project, an empty `cards/`, and a `HOME` of its own so
/// that a default database, if one were ever opened, would land somewhere this
/// test can see.
fn temp_repo() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "trailchart-default-{}-{unique}",
        std::process::id()
    ));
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

/// Run `tt` the way a fresh shell would: no source flag, no `TT_*` set at all.
fn tt(root: &Path, args: &[&str]) -> Output {
    Process::new(env!("CARGO_BIN_EXE_tt"))
        .current_dir(root)
        .args(args)
        .env("HOME", root.join("home"))
        .env_remove("XDG_DATA_HOME")
        .env_remove("TT_SOURCE")
        .env_remove("TT_DB")
        .env_remove("TT_SERVER")
        .env_remove("TT_TOKEN")
        .env_remove("TT_PROJECT")
        .env_remove("TT_AGENT")
        .env_remove("TT_EVENT_ID")
        .output()
        .expect("tt must run")
}

fn card_path(root: &Path, id: &str) -> PathBuf {
    root.join(format!("trailchart/demo/cards/{id}.md"))
}

fn doc(state: CardState, now: i64) -> CardDoc {
    let mut meta = CardMeta {
        id: ID.to_owned(),
        title: "demo work".to_owned(),
        state,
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
        created: format_stamp(now - 60),
    };
    match state {
        CardState::Idle => {}
        CardState::InProgress => {
            meta.owner = Some("hermes".to_owned());
            meta.claimed_at = Some(format_stamp(now - 30));
            meta.attempts = 1;
        }
        CardState::Blocked => {
            meta.owner = Some("hermes".to_owned());
            meta.blocked_on = Some("human".to_owned());
            meta.blocked_reason = Some("which host?".to_owned());
            meta.attempts = 1;
        }
        CardState::Done => {
            meta.owner = Some("hermes".to_owned());
            meta.attempts = 1;
        }
    }
    CardDoc {
        meta,
        body: "The prose the file owns.".to_owned(),
    }
}

fn seed(root: &Path, card: &CardDoc) {
    std::fs::write(card_path(root, ID), card.render().unwrap()).unwrap();
}

/// What a card file means, with the wall clock taken out.
///
/// Both sources stamp `claimed_at` and `verified_at` from the same clock, so two
/// runs that straddle a second boundary write different bytes for the same
/// board. The bytes are an implementation detail; what the test is about is the
/// state each verb lands in, who owns the card, and which facts the file
/// carries. Instants are therefore compared by presence, never by value.
#[derive(Debug, PartialEq, Eq)]
struct Meaning {
    id: String,
    title: String,
    state: CardState,
    owner: Option<String>,
    attempts: u32,
    blocked_on: Option<String>,
    blocked_reason: Option<String>,
    depends_on: Vec<String>,
    claimed: bool,
    verified: bool,
    body: String,
}

fn meaning(doc: &CardDoc) -> Meaning {
    Meaning {
        id: doc.meta.id.clone(),
        title: doc.meta.title.clone(),
        state: doc.meta.state,
        owner: doc.meta.owner.clone(),
        attempts: doc.meta.attempts,
        blocked_on: doc.meta.blocked_on.clone(),
        blocked_reason: doc.meta.blocked_reason.clone(),
        depends_on: doc.meta.depends_on.clone(),
        claimed: doc.meta.claimed_at.is_some(),
        verified: doc.meta.verified_at.is_some(),
        body: doc.body.clone(),
    }
}

/// The file as the domain card the machine needs — the same shape the file
/// backend builds: no version, and a lease no file records.
fn machine_card(card: &CardDoc, now: i64) -> Card {
    let meta = &card.meta;
    Card {
        id: CardId::parse(meta.id.clone()).unwrap(),
        state: meta.state,
        owner: meta
            .owner
            .as_ref()
            .map(|name| AgentId::parse(name.clone()).unwrap()),
        lease_expires_at: (meta.state == CardState::InProgress).then_some(now + 3_600),
        blocked_on: meta.blocked_on.as_deref().and_then(BlockedOn::parse),
        blocked_reason: meta.blocked_reason.clone(),
        depends_on: None,
        attempts: meta.attempts,
        reopens: 0,
        version: 1,
        verified_at: None,
        reviewed_by: None,
        reviewed_at: None,
        reviewed_version: None,
        evidence: None,
        created_at: trailchart::protocol::parse_stamp(&meta.created).unwrap(),
        updated_at: meta
            .claimed_at
            .as_deref()
            .and_then(trailchart::protocol::parse_stamp)
            .unwrap_or_else(|| trailchart::protocol::parse_stamp(&meta.created).unwrap()),
    }
}

/// One cell of the table: the command, the argv that expresses it, and the actor
/// the CLI will act as. Human-only verbs take no `--as`, which is why the actor
/// is carried rather than derived from the argv.
struct Cell {
    command: Command,
    argv: Vec<&'static str>,
    actor: Actor,
}

fn cells() -> Vec<Cell> {
    let mut out = Vec::new();
    for (actor, name) in [
        (Actor::Agent(AgentId::parse("hermes").unwrap()), "hermes"),
        (Actor::Human, "human"),
    ] {
        let argv = |verb: &'static str, rest: Vec<&'static str>| {
            let mut argv = vec![verb, ID];
            argv.extend(rest);
            argv
        };
        out.push(Cell {
            command: Command::claim(1_800, 1),
            argv: argv("claim", vec!["--as", name]),
            actor: actor.clone(),
        });
        out.push(Cell {
            command: Command::renew(1_800, 1),
            argv: argv("renew", vec!["--as", name, "--lease", "3600"]),
            actor: actor.clone(),
        });
        out.push(Cell {
            command: Command::release(Some("handing back"), 1),
            argv: argv("release", vec!["--as", name, "--reason", "handing back"]),
            actor: actor.clone(),
        });
        out.push(Cell {
            command: Command::block(BlockedOn::Human, "need a decision", None, 1),
            argv: argv(
                "block",
                vec!["--as", name, "--on", "human", "--reason", "need a decision"],
            ),
            actor: actor.clone(),
        });
        out.push(Cell {
            command: Command::unblock(1),
            argv: argv("unblock", vec!["--as", name]),
            actor: actor.clone(),
        });
        out.push(Cell {
            command: Command::done(Some("finished"), 1),
            argv: argv("done", vec!["--as", name, "--reason", "finished"]),
            actor: actor.clone(),
        });
        out.push(Cell {
            command: Command::reopen("not good enough", 1),
            argv: argv("reopen", vec!["--as", name, "--reason", "not good enough"]),
            actor: actor.clone(),
        });
    }
    // Human-only verbs: there is no `--as` to give, and the CLI always acts as
    // the human for them.
    out.push(Cell {
        command: Command::human_done("I did this one myself", 1),
        argv: vec!["human-done", ID, "--reason", "I did this one myself"],
        actor: Actor::Human,
    });
    out.push(Cell {
        command: Command::verify(1),
        argv: vec!["verify", ID],
        actor: Actor::Human,
    });
    out.push(Cell {
        command: Command::force_release("the agent died", 1),
        argv: vec!["force-release", ID, "--reason", "the agent died"],
        actor: Actor::Human,
    });
    out
}

/// The whole table, on the default source: every state, every verb, both actors.
///
/// Each cell is run twice — once with no flags and once with `--source files` —
/// and both runs must agree with the state machine. The default is only correct
/// if it is the same board the flag always described.
#[test]
fn the_state_verb_table_holds_on_the_default_source() {
    let root = temp_repo();
    // The fixture's instants are derived from the wall clock, because `tt` reads
    // it; the machine is given the same clock through `now`.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap();
    let (mut accepted, mut refused, mut narrowed) = (0, 0, 0);
    for state in CardState::ALL {
        for cell in cells() {
            let fixture = doc(state, now);
            seed(&root, &fixture);
            let default = tt(&root, &cell.argv);
            let after_default = std::fs::read_to_string(card_path(&root, ID)).unwrap();

            seed(&root, &fixture);
            let mut explicit = cell.argv.clone();
            explicit.insert(0, "files");
            explicit.insert(0, "--source");
            let flagged = tt(&root, &explicit);
            let after_flagged = std::fs::read_to_string(card_path(&root, ID)).unwrap();

            assert_eq!(
                default.status.code(),
                flagged.status.code(),
                "{state} + {} as {}: the default source disagreed with --source files ({})",
                cell.command.name(),
                cell.actor,
                String::from_utf8_lossy(&default.stderr)
            );
            let default_card = CardDoc::parse(&after_default)
                .expect("the default run left a card file that parses");
            let flagged_card = CardDoc::parse(&after_flagged)
                .expect("the --source files run left a card file that parses");
            // Same board, not the same bytes: the two runs are seconds apart, so
            // `claimed_at` and `verified_at` may differ while the board does not.
            assert_eq!(
                meaning(&default_card),
                meaning(&flagged_card),
                "{state} + {} as {}: the default source wrote a different card",
                cell.command.name(),
                cell.actor
            );
            // Creation time is the fixture's, not either run's clock: no verb may
            // move it, and both sources must hand it back unchanged.
            assert_eq!(
                default_card.meta.created,
                fixture.meta.created,
                "{state} + {} as {}: the default source rewrote the creation time",
                cell.command.name(),
                cell.actor
            );
            assert_eq!(
                flagged_card.meta.created,
                fixture.meta.created,
                "{state} + {} as {}: --source files rewrote the creation time",
                cell.command.name(),
                cell.actor
            );

            let machine = trailchart::state::apply(
                &machine_card(&fixture, now),
                &cell.actor,
                &cell.command,
                now,
            );
            let why = format!(
                "{state} + {} as {}: default source exited {:?} ({})",
                cell.command.name(),
                cell.actor,
                default.status.code(),
                String::from_utf8_lossy(&default.stderr)
            );
            match (&machine, default.status.success()) {
                (Ok(transition), true) => {
                    accepted += 1;
                    assert_eq!(
                        default_card.meta.state, transition.card.state,
                        "{why}: the file does not hold what the machine applied"
                    );
                }
                (Err(_), false) => refused += 1,
                // A file board may refuse more than the machine, but only where
                // the file cannot keep the fact: there is no lease to push out,
                // and saying "renewed" would describe a deadline that is not
                // there. Every other extra refusal is a translation bug.
                (Ok(_), false) if cell.command.name() == "renew" => {
                    narrowed += 1;
                    assert!(
                        String::from_utf8_lossy(&default.stderr).contains("no leases"),
                        "{why}: renew must refuse for the missing lease, not another reason"
                    );
                }
                (Ok(_), false) => panic!("{why}: the machine accepts this and the CLI refused"),
                (Err(err), true) => {
                    panic!("{why}: the CLI accepted what the machine refuses: {err}")
                }
            }
        }
    }

    assert!(
        accepted > 0,
        "a table where nothing is accepted proves nothing"
    );
    assert!(
        refused > 0,
        "a table where nothing is refused proves nothing"
    );
    // `renew` is the one cell the file cannot honour, once per state where the
    // machine allows it (in_progress only) and once per actor.
    assert_eq!(narrowed, 2, "only renew may be refused beyond the machine");
    // The default is the file board, so no database may have been touched on the
    // way through 68 commands.
    assert!(
        !root
            .join("home/.local/share/trailchart/trailchart.db")
            .exists(),
        "the default source opened a database"
    );
}

/// This repository's own board is the migration proof: it must read the same
/// before and after the flip — same cards, same states, same owners.
#[test]
fn this_repository_board_reads_the_same_with_and_without_the_flag() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("the crate sits two levels under the repository root")
        .to_path_buf();
    assert!(
        root.join("trailchart/trailchart/board.toml").is_file(),
        "the repository's own board is missing at {}",
        root.display()
    );

    let default = tt(&root, &["list", "--json"]);
    assert!(
        default.status.success(),
        "default source list failed: {}",
        String::from_utf8_lossy(&default.stderr)
    );
    let flagged = tt(&root, &["--source", "files", "list", "--json"]);
    assert!(
        flagged.status.success(),
        "{}",
        String::from_utf8_lossy(&flagged.stderr)
    );
    assert_eq!(
        default.stdout, flagged.stdout,
        "the flip changed what this repository's board says"
    );

    let cards: Vec<serde_json::Value> = serde_json::from_slice(&default.stdout).unwrap();
    assert!(
        !cards.is_empty(),
        "this repository has a board; reading it found nothing"
    );

    // Every card the CLI printed is the card the file holds: same ids, same
    // states, same owners, byte for byte on the facts a file owns.
    for view in &cards {
        let id = view["id"].as_str().unwrap();
        let path = root.join(format!("trailchart/trailchart/cards/{id}.md"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "the CLI printed {id}, which has no file at {}: {e}",
                path.display()
            )
        });
        let doc = CardDoc::parse(&text).unwrap();
        assert_eq!(doc.meta.id, id);
        assert_eq!(
            view["state"].as_str(),
            Some(doc.meta.state.as_str()),
            "{id}"
        );
        assert_eq!(
            view["owner"].as_str(),
            doc.meta.owner.as_deref(),
            "{id}: owner"
        );
        assert_eq!(
            view["project"].as_str(),
            Some("trailchart"),
            "{id}: project"
        );
    }
}

/// An explicit source that contradicts a flag is a usage error naming both,
/// instead of one of them quietly winning.
#[test]
fn an_explicit_source_that_contradicts_a_flag_is_a_usage_error() {
    let root = temp_repo();
    let db = root.join("board.db");
    let cases: [(&[&str], &str); 3] = [
        (&["--source", "files", "--db"], "--db"),
        (&["--source", "files", "--server"], "--server"),
        (&["--source", "db", "--server"], "--server"),
    ];
    for (flags, named) in cases {
        let mut argv = flags.to_vec();
        argv.push(if named == "--db" {
            "/tmp/nowhere.db"
        } else {
            "http://127.0.0.1:1"
        });
        argv.push("status");
        let output = tt(&root, &argv);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{argv:?} must be exit 1, got {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout)
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(named) && stderr.contains("--source"),
            "{argv:?} must name both flags: {stderr}"
        );
        assert!(
            stderr.contains("different boards"),
            "the refusal must say why: {stderr}"
        );
    }
    assert!(!db.exists(), "a refused command created a database");
}

/// `TT_DB` in a checkout means that database: the presence of `trailchart/` is
/// never an inference. This is the desktop default the manual promises.
#[test]
fn a_database_flag_wins_over_a_repository_that_happens_to_be_here() {
    let root = temp_repo();
    seed(&root, &doc(CardState::Idle, 1_700_000_000));
    let db = root.join("board.db");

    let output = tt(&root, &["--db", db.to_str().unwrap(), "list", "--json"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let body = String::from_utf8_lossy(&output.stdout);
    assert!(
        !body.contains(ID),
        "the repository's file was read although --db was given: {body}"
    );
    assert!(db.is_file(), "--db was not the source that was opened");

    // The same board, asked for by name: `--source db` is the explicit spelling
    // of what the flag already said.
    let named = tt(
        &root,
        &[
            "--source",
            "db",
            "--db",
            db.to_str().unwrap(),
            "list",
            "--json",
        ],
    );
    assert!(
        named.status.success(),
        "{}",
        String::from_utf8_lossy(&named.stderr)
    );
    assert_eq!(
        named.stdout, output.stdout,
        "--source db and --db disagreed"
    );

    // With no `--db`, `--source db` means the default path, not the files.
    let default = tt(&root, &["--source", "db", "list", "--json"]);
    assert!(
        default.status.success(),
        "{}",
        String::from_utf8_lossy(&default.stderr)
    );
    assert!(
        root.join("home/.local/share/trailchart/trailchart.db")
            .is_file(),
        "--source db did not use the default database path"
    );
}

/// A stale claim needs an act, because no clock expires it.
#[test]
fn take_reclaim_clears_only_a_claim_older_than_the_age() {
    let root = temp_repo();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap();
    let mut old = doc(CardState::InProgress, now);
    old.meta.claimed_at = Some(format_stamp(now - 3 * 3_600));
    seed(&root, &old);

    let output = tt(
        &root,
        &[
            "--project",
            "demo",
            "take",
            "--reclaim",
            "2h",
            "--reason",
            "hermes died on this one",
        ],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(ID) && stdout.contains("hermes died on this one"),
        "the sweep must name the card and the reason: {stdout}"
    );
    let text = std::fs::read_to_string(card_path(&root, ID)).unwrap();
    assert!(text.contains("state = \"idle\""), "{text}");
    assert!(!text.contains("owner"), "{text}");
    assert!(!text.contains("claimed_at"), "{text}");

    // Claimed a minute ago: not stale, and said so without touching a byte.
    let mut recent = doc(CardState::InProgress, now);
    recent.meta.claimed_at = Some(format_stamp(now - 60));
    seed(&root, &recent);
    let before = std::fs::read_to_string(card_path(&root, ID)).unwrap();
    let again = tt(&root, &["--project", "demo", "take", "--reclaim", "2h"]);
    assert!(again.status.success());
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("no claim older than 2h"),
        "{}",
        String::from_utf8_lossy(&again.stdout)
    );
    assert_eq!(
        before,
        std::fs::read_to_string(card_path(&root, ID)).unwrap(),
        "a fresh claim was rewritten"
    );
}

/// `--reclaim` is file mode's act, and the two modes do not pretend otherwise.
#[test]
fn reclaim_names_the_mode_it_belongs_to() {
    let root = temp_repo();
    seed(&root, &doc(CardState::Idle, 1_700_000_000));

    let db = root.join("board.db");
    let output = tt(
        &root,
        &["--db", db.to_str().unwrap(), "take", "--reclaim", "2h"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("file mode only"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mixed = tt(&root, &["take", "--reclaim", "2h", "--as", "hermes"]);
    assert_eq!(mixed.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&mixed.stderr).contains("claims nothing"),
        "{}",
        String::from_utf8_lossy(&mixed.stderr)
    );

    let bad = tt(&root, &["take", "--reclaim", "soon"]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("--reclaim soon"),
        "{}",
        String::from_utf8_lossy(&bad.stderr)
    );
}

/// The retired verbs: `export` and `import` refuse in one sentence pointing at
/// `new` and `check`; `pull` and `push` are no-ops that say so.
#[test]
fn the_copy_verbs_refuse_or_no_op_on_the_default_source() {
    let root = temp_repo();
    seed(&root, &doc(CardState::Idle, 1_700_000_000));

    for verb in ["export", "import"] {
        let output = tt(&root, &["--project", "demo", verb]);
        assert_eq!(output.status.code(), Some(4), "{verb}: {:?}", output.status);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(stderr.lines().count(), 1, "one sentence: {stderr}");
        assert!(stderr.contains("files are the board"), "{stderr}");
        assert!(
            stderr.contains("`tt new`") && stderr.contains("`tt check`"),
            "the refusal must point at what does work: {stderr}"
        );
    }

    let pull = tt(&root, &["--project", "demo", "pull"]);
    assert!(pull.status.success());
    assert!(String::from_utf8_lossy(&pull.stdout).contains("nothing to pull"));

    let push = tt(&root, &["--project", "demo", "push", "--as", "hermes"]);
    assert!(push.status.success());
    assert!(String::from_utf8_lossy(&push.stdout).contains("nothing to push"));

    // The no-ops still parse as JSON, so a script watching them keeps working.
    let json = tt(
        &root,
        &["--project", "demo", "push", "--as", "hermes", "--json"],
    );
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["sent"], 0);
    assert_eq!(value["settled"], 0);
}

/// A repository that has never held a board, so `init` has something to do.
fn bare_repo() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("trailchart-init-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(root.join("home")).unwrap();
    root
}

#[test]
fn init_starts_the_board_where_there_was_none_and_says_so_the_second_time() {
    let root = bare_repo();
    let first = tt(&root, &["init"]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(root.join("trailchart/main/board.toml").is_file());
    assert!(root.join("trailchart/main/cards").is_dir());
    assert!(String::from_utf8_lossy(&first.stdout).contains("trailchart/main/"));

    let second = tt(&root, &["init"]);
    assert!(second.status.success());
    assert_eq!(
        String::from_utf8_lossy(&second.stdout).trim(),
        "trailchart/main/ is already a board"
    );
    // Idempotent means the second run left nothing new behind.
    assert!(
        root.join("trailchart/main/cards")
            .read_dir()
            .unwrap()
            .next()
            .is_none()
    );
}

#[test]
fn init_starts_the_project_it_was_named() {
    let root = bare_repo();
    let out = tt(&root, &["--project", "ferry", "init"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(root.join("trailchart/ferry/board.toml").is_file());
}

#[test]
fn check_names_the_retired_default_directory_instead_of_adopting_it() {
    let root = bare_repo();
    let stale = root.join("trailchart/default");
    std::fs::create_dir_all(stale.join("cards")).unwrap();
    std::fs::write(
        stale.join("board.toml"),
        BoardFile::new("default", "Default").render().unwrap(),
    )
    .unwrap();

    let out = tt(&root, &["check"]);
    assert_eq!(out.status.code(), Some(4), "a retired name is a rejection");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("git mv trailchart/default trailchart/main"),
        "the message must carry the command: {said}"
    );
}

#[test]
fn accept_verifies_reviewed_cards_and_a_dry_run_changes_nothing() {
    let root = bare_repo();
    assert!(tt(&root, &["init"]).status.success());
    let created = tt(&root, &["new", "--title", "accept me"]);
    let id = String::from_utf8_lossy(&created.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    let steps: [&[&str]; 3] = [
        &["claim", &id, "--as", "hermes"],
        &["done", &id, "--as", "hermes", "--reason", "ok"],
        &[
            "review",
            &id,
            "--as",
            "reviewer",
            "--evidence",
            "ran: x; read: y; not checked: z",
        ],
    ];
    for args in steps {
        let out = tt(&root, args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let card = root.join(format!("trailchart/main/cards/{id}.md"));
    let dry = tt(&root, &["accept"]);
    assert!(dry.status.success());
    assert!(
        String::from_utf8_lossy(&dry.stdout).contains("would be accepted"),
        "a dry run says what it would do"
    );
    // Before acceptance the review is current, so the audit can see it. After acceptance
    // the transition voids it - which is the flaw carded as trailchart-0028: the record of
    // who reviewed an accepted card is erased by the acceptance itself.
    let audit = tt(&root, &["audit"]);
    assert!(
        String::from_utf8_lossy(&audit.stdout).contains("1 reviewed"),
        "{}",
        String::from_utf8_lossy(&audit.stdout)
    );
    assert!(
        !std::fs::read_to_string(&card)
            .unwrap()
            .contains("verified_at")
    );

    let real = tt(&root, &["accept", "--yes"]);
    assert!(
        real.status.success(),
        "{}",
        String::from_utf8_lossy(&real.stderr)
    );
    assert!(
        std::fs::read_to_string(&card)
            .unwrap()
            .contains("verified_at"),
        "the acceptance is in the file"
    );

    let after = tt(&root, &["audit"]);
    let said = String::from_utf8_lossy(&after.stdout);
    assert!(
        said.contains("1 reviewed") && said.contains("1 accepted"),
        "the acceptance keeps the provenance it leaned on: {said}"
    );
}
