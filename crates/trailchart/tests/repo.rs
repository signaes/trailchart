//! The repository layout: discovery, writing, and the checks that keep a
//! hand-edited board honest.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use trailchart::cli::repo::Repo;
use trailchart::protocol::{BoardFile, CardDoc, CardMeta};
use trailchart::state::CardState;

fn temp_repo() -> PathBuf {
    // A counter, not a clock: two tests running in parallel can land in the same
    // microsecond, share a directory, and one renames the other's project.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("trailchart-repo-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(dir.join("trailchart")).unwrap();
    dir
}

fn card(id: &str, state: CardState, depends_on: Vec<&str>) -> CardDoc {
    CardDoc {
        meta: CardMeta {
            id: id.to_owned(),
            title: format!("work for {id}"),
            state,
            owner: None,
            claimed_at: None,
            attempts: 0,
            blocked_on: None,
            blocked_reason: None,
            depends_on: depends_on.into_iter().map(str::to_owned).collect(),
            verified_at: None,
            reviewed_by: None,
            reviewed_at: None,
            reviewed_version: None,
            evidence: None,
            created: "2026-12-10T11:00:00Z".to_owned(),
        },
        body: "Do the thing.".to_owned(),
    }
}

#[test]
fn discovery_finds_the_directory_from_a_nested_path() {
    let root = temp_repo();
    let repo = Repo::find(&root).expect("trailchart/ is right there");
    assert_eq!(repo.root(), root.join("trailchart"));

    let deeper = root.join("trailchart").join("demo").join("cards");
    std::fs::create_dir_all(&deeper).unwrap();
    let found = Repo::find(&deeper).expect("it walks up");
    assert_eq!(found.root(), root.join("trailchart"));

    let missing = std::env::temp_dir().join("trailchart-nothing-here");
    assert!(Repo::find(&missing).is_err());
}

#[test]
fn a_project_round_trips_through_disk() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();

    let created = repo.create("demo", Some("Demo")).unwrap();
    assert_eq!(created.file.slug, "demo");
    assert_eq!(created.file.title, "Demo");

    let doc = card("demo-0001", CardState::Idle, vec![]);
    created.write_card(&doc).unwrap();

    let loaded = repo.load("demo").unwrap();
    assert_eq!(loaded.cards.len(), 1);
    assert_eq!(loaded.cards[0], doc, "the file is the card, byte for byte");
    assert_eq!(repo.projects().unwrap(), vec!["demo"]);

    let on_disk = std::fs::read_to_string(created.card_path("demo-0001")).unwrap();
    assert!(on_disk.starts_with("+++\n"), "{on_disk}");
}

#[test]
fn a_clean_project_checks_clean() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    let project = repo.create("demo", None).unwrap();
    project
        .write_card(&card("demo-0002", CardState::Idle, vec!["demo-0001"]))
        .unwrap();
    project
        .write_card(&card("demo-0001", CardState::Done, vec![]))
        .unwrap();

    let loaded = repo.load("demo").unwrap();
    assert_eq!(loaded.check(), Vec::<String>::new());
}

#[test]
fn a_manifest_that_disagrees_with_its_directory_is_caught() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    let project = repo.create("demo", None).unwrap();
    // Rename the directory behind the manifest's back.
    let renamed = project.dir.with_file_name("renamed");
    std::fs::rename(&project.dir, &renamed).unwrap();

    let loaded = repo.load("renamed").unwrap();
    let problems = loaded.check();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("rename one of them"), "{problems:?}");
}

#[test]
fn duplicate_ids_and_dangling_dependencies_are_caught() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    let project = repo.create("demo", None).unwrap();
    let doc = card("demo-0001", CardState::Idle, vec!["demo-0009"]);
    project.write_card(&doc).unwrap();
    // A second file with the same id, as a bad merge would leave behind.
    std::fs::write(
        project.dir.join("cards").join("copy.md"),
        doc.render().unwrap(),
    )
    .unwrap();

    let loaded = repo.load("demo").unwrap();
    let problems = loaded.check();
    assert!(
        problems.iter().any(|p| p.contains("appears in 2 files")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("depends_on 'demo-0009' is not in this project")),
        "{problems:?}"
    );
}

#[test]
fn a_card_in_the_wrong_project_is_caught() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    let project = repo.create("demo", None).unwrap();
    project
        .write_card(&card("other-0001", CardState::Idle, vec![]))
        .unwrap();

    let loaded = repo.load("demo").unwrap();
    let problems = loaded.check();
    assert!(
        problems.iter().any(|p| p.contains("does not belong here")),
        "{problems:?}"
    );
}

#[test]
fn creating_a_project_twice_is_refused() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    repo.create("demo", None).unwrap();
    assert!(repo.create("demo", None).is_err());
    assert!(repo.load("ghost").is_err());
}

#[test]
fn numbers_are_allocated_above_the_highest_one_taken() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    let project = repo.create("demo", None).unwrap();
    assert_eq!(project.next_number(), 1, "an empty project starts at one");

    project
        .write_card(&card("demo-0001", CardState::Idle, vec![]))
        .unwrap();
    project
        .write_card(&card("demo-0007", CardState::Idle, vec![]))
        .unwrap();
    // Gaps are not filled: a removed card must never come back as a new one.
    assert_eq!(repo.load("demo").unwrap().next_number(), 8);
}

#[test]
fn pull_absorbs_state_and_owners_but_never_the_prose() {
    let mut doc = card("demo-0001", CardState::Idle, vec!["demo-0002"]);
    let view = trailchart::protocol::CardView {
        id: "demo-0001".to_owned(),
        project: "demo".to_owned(),
        title: "a title the board has but the file does not".to_owned(),
        body: Some("board prose".to_owned()),
        state: "in_progress".to_owned(),
        owner: Some("hermes".to_owned()),
        lease_expires_at: Some(1_700_000_600),
        blocked_on: None,
        blocked_reason: None,
        depends_on: Some("demo-0002".to_owned()),
        attempts: 2,
        reopens: 0,
        version: 5,
        verified_at: None,
        reviewed_by: None,
        reviewed_at: None,
        reviewed_version: None,
        evidence: None,
        created_at: 1_700_000_000,
        updated_at: 1_700_000_100,
    };

    assert!(
        trailchart::cli::repo::absorb(&mut doc, &view),
        "something changed"
    );
    assert_eq!(doc.meta.state, CardState::InProgress);
    assert_eq!(doc.meta.owner.as_deref(), Some("hermes"));
    assert_eq!(doc.meta.attempts, 2);
    assert_eq!(
        doc.meta.title, "work for demo-0001",
        "the file keeps its title"
    );
    assert_eq!(doc.body, "Do the thing.", "the file keeps its prose");
    assert_eq!(doc.meta.depends_on, vec!["demo-0002".to_owned()]);

    assert!(
        !trailchart::cli::repo::absorb(&mut doc, &view),
        "a second pull changes nothing, so it writes nothing"
    );
}

#[test]
fn a_repository_refuses_an_acceptance_older_than_the_card() {
    let root = temp_repo();
    let repo = Repo::find(&root).unwrap();
    let project = repo.create("demo", None).unwrap();
    let mut doc = card("demo-0001", CardState::Done, vec![]);
    // The witness is verified before the card exists: a contradiction `check`
    // has to catch, because nobody reads a timestamp pair in a diff.
    doc.meta.verified_at = Some("2026-12-10T09:00:00Z".to_owned());
    project.write_card(&doc).unwrap();

    let problems = repo.load("demo").unwrap().check();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("predates"), "{problems:?}");
    assert!(
        problems[0].contains("2026-12-10T09:00:00Z")
            && problems[0].contains("2026-12-10T11:00:00Z"),
        "{problems:?}"
    );
}

/// Run `tt` against a local database, with every `TT_*` variable that could
/// redirect it removed.
fn tt(root: &Path, db: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tt"))
        .current_dir(root)
        .args(args)
        .env("TT_DB", db)
        .env_remove("TT_SERVER")
        .env_remove("TT_TOKEN")
        .env_remove("TT_PROJECT")
        .env_remove("TT_SOURCE")
        .env_remove("TT_AGENT")
        .output()
        .expect("tt must run")
}

/// A repository with one directory per slug, one card in each.
fn two_project_repo(root: &Path) {
    for slug in ["alpha", "beta"] {
        let dir = root.join("trailchart").join(slug);
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        let board = BoardFile::new(slug, slug);
        std::fs::write(dir.join("board.toml"), board.render().unwrap()).unwrap();
        std::fs::write(
            dir.join("cards").join(format!("{slug}-0001.md")),
            card(&format!("{slug}-0001"), CardState::Idle, vec![])
                .render()
                .unwrap(),
        )
        .unwrap();
    }
}

#[test]
fn import_files_each_card_in_the_project_of_its_directory() {
    let root = temp_repo();
    let db = root.join("board.db");
    two_project_repo(&root);

    // The board must know a project before a card can land in it; creating one
    // is a separate, human act.
    for slug in ["alpha", "beta"] {
        let created = tt(&root, &db, &["project", "new", slug]);
        assert!(
            created.status.success(),
            "project new {slug}: {}",
            String::from_utf8_lossy(&created.stderr)
        );
    }

    let imported = tt(&root, &db, &["import", "--dir", "."]);
    assert!(
        imported.status.success(),
        "import: {}",
        String::from_utf8_lossy(&imported.stderr)
    );

    // No `--project` anywhere: each card must land in the project whose
    // directory holds it, not in `default` and not in the other one.
    for slug in ["alpha", "beta"] {
        let shown = tt(&root, &db, &["show", &format!("{slug}-0001"), "--json"]);
        let body = String::from_utf8_lossy(&shown.stdout);
        assert!(
            body.contains(&format!("\"project\": \"{slug}\"")),
            "{slug}-0001 landed in the wrong project: {body}"
        );
    }
    let default = tt(&root, &db, &["--project", "default", "list", "--json"]);
    let body = String::from_utf8_lossy(&default.stdout);
    assert!(
        !body.contains("alpha-0001") && !body.contains("beta-0001"),
        "the default project swallowed the import: {body}"
    );
}

#[test]
fn import_refuses_a_project_the_repository_does_not_hold() {
    let root = temp_repo();
    let db = root.join("board.db");
    two_project_repo(&root);

    let refused = tt(&root, &db, &["--project", "ghost", "import", "--dir", "."]);
    assert_eq!(
        refused.status.code(),
        Some(1),
        "a --project the repository lacks is usage, not a filter: {:?}",
        String::from_utf8_lossy(&refused.stderr)
    );
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("ghost") && stderr.contains("alpha") && stderr.contains("beta"),
        "the message must name the slug asked for and the ones present: {stderr}"
    );
    let listed = tt(&root, &db, &["list", "--json"]);
    let body = String::from_utf8_lossy(&listed.stdout);
    assert!(
        !body.contains("alpha-0001") && !body.contains("beta-0001"),
        "a refused import still created cards: {body}"
    );
}
