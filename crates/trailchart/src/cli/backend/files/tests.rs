//! The file backend against the machine: every state, every verb, both actors.
//!
//! The table is the point. File mode delegates legality to `crate::state`,
//! so a cell where the file backend accepts an edge the machine refuses is a
//! bug in the translation, not a policy choice — and it fails here.

use std::sync::atomic::{AtomicU64, Ordering};

use super::{Files, card};
use crate::cli::backend::Backend;
use crate::cli::error::CliError;
use crate::cli::repo;
use crate::protocol::{CardDoc, CardMeta, format_stamp};
use crate::state::{Actor, AgentId, BlockedOn, CardId, CardState, Command};

const NOW: i64 = 1_700_000_000;
const ID: &str = "demo-0001";

fn files() -> Files {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT.fetch_add(1, Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("trailchart-files-{}-{unique}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let repo = repo::locate(Some(&root)).unwrap();
    repo.create("demo", None).unwrap();
    Files {
        repo,
        project: Some("demo".to_owned()),
        now: NOW,
    }
}

fn fixture(state: CardState) -> CardDoc {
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
        created: format_stamp(NOW - 60),
    };
    match state {
        CardState::Idle => {}
        CardState::InProgress => {
            meta.owner = Some("hermes".to_owned());
            meta.claimed_at = Some(format_stamp(NOW - 30));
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

fn commands() -> Vec<Command> {
    vec![
        Command::claim(1_800, 1),
        Command::renew(1_800, 1),
        Command::release(Some("handing back"), 1),
        Command::block(BlockedOn::Human, "need a decision", None, 1),
        Command::unblock(1),
        Command::done(Some("finished"), 1),
        Command::reopen("not good enough", 1),
        Command::human_done("I did this one myself", 1),
        Command::verify(1),
        Command::force_release("the agent died", 1),
    ]
}

fn agent() -> Actor {
    Actor::Agent(AgentId::parse("hermes").unwrap())
}

fn write(files: &Files, doc: &CardDoc) {
    files.repo.load("demo").unwrap().write_card(doc).unwrap();
}

fn load(files: &Files) -> CardDoc {
    files
        .repo
        .load("demo")
        .unwrap()
        .cards
        .into_iter()
        .find(|doc| doc.meta.id == ID)
        .expect("the card is on disk")
}

#[test]
fn every_file_transition_matches_the_machine() {
    let mut files = files();
    let mut accepted = 0;
    for state in CardState::ALL {
        for command in commands() {
            for actor in [agent(), Actor::Human] {
                let doc = fixture(state);
                write(&files, &doc);
                let machine_card = card::to_card(&doc, NOW).unwrap();
                let machine = crate::state::apply(&machine_card, &actor, &command, NOW);
                let got = files.apply(&actor, ID, &command, "test");

                match (&got, &machine) {
                    (Ok(outcome), Ok(transition)) => {
                        accepted += 1;
                        assert_eq!(
                            outcome.card.state,
                            transition.card.state.as_str(),
                            "{state} + {} as {actor}: the file and the machine landed apart",
                            command.name()
                        );
                        assert_eq!(
                            load(&files).meta.state,
                            transition.card.state,
                            "{state} + {} as {actor}: what was written is not what was applied",
                            command.name()
                        );
                    }
                    // A file board may refuse more than the machine (no leases),
                    // but it may never accept an edge the machine forbids.
                    (Ok(_), Err(err)) => panic!(
                        "{state} + {} as {actor}: file mode accepted what the machine refuses: {err}",
                        command.name()
                    ),
                    (Err(_), _) => {}
                }
            }
        }
    }
    assert!(
        accepted > 0,
        "a table where nothing is accepted proves nothing"
    );
}

#[test]
fn claim_stamps_claimed_at_and_release_clears_it() {
    let mut files = files();
    write(&files, &fixture(CardState::Idle));
    let hermes = agent();

    files
        .apply(&hermes, ID, &Command::claim(900, 1), "e")
        .unwrap();
    let doc = load(&files);
    assert_eq!(doc.meta.state, CardState::InProgress);
    assert_eq!(doc.meta.owner.as_deref(), Some("hermes"));
    assert_eq!(
        doc.meta.claimed_at.as_deref(),
        Some(format_stamp(NOW).as_str()),
        "a claim records when it began"
    );

    files
        .apply(&hermes, ID, &Command::release(None, 1), "e")
        .unwrap();
    let doc = load(&files);
    assert_eq!(doc.meta.state, CardState::Idle);
    assert!(doc.meta.owner.is_none());
    assert!(doc.meta.claimed_at.is_none(), "idle is not claimed");
    let path = files.repo.load("demo").unwrap().card_path(ID);
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains("claimed_at"), "{text}");
}

#[test]
fn renew_is_refused_because_there_is_no_lease_to_push_out() {
    let mut files = files();
    write(&files, &fixture(CardState::InProgress));
    let before = load(&files);

    let error = files
        .apply(&agent(), ID, &Command::renew(900, 1), "e")
        .unwrap_err();
    assert!(error.to_string().contains("no leases"), "{error}");
    assert_eq!(load(&files), before, "a refused renew writes nothing");
}

#[test]
fn a_file_has_no_version_to_check() {
    let mut files = files();
    write(&files, &fixture(CardState::Idle));
    let error = files
        .apply(&agent(), ID, &Command::claim(900, 2), "e")
        .unwrap_err();
    assert!(matches!(error, CliError::Rejected(_)), "{error:?}");
    assert!(error.to_string().contains("no version"), "{error}");
    // Nothing was written by the refused command.
    assert_eq!(load(&files).meta.state, CardState::Idle);
}

#[test]
fn new_allocates_above_the_highest_number_and_never_fills_a_gap() {
    let mut files = files();
    for id in ["demo-0001", "demo-0007"] {
        let mut doc = fixture(CardState::Idle);
        doc.meta.id = id.to_owned();
        write(&files, &doc);
    }

    let first = files.create_numbered(None, "next", None).unwrap().unwrap();
    assert_eq!(first.id, "demo-0008", "a gap is not a free slot");
    let second = files
        .create_numbered(None, "after that", None)
        .unwrap()
        .unwrap();
    assert_eq!(
        second.id, "demo-0009",
        "the scan sees the file just written"
    );
    assert!(files.get("demo-0009").unwrap().is_some());
}

#[test]
fn a_dependency_is_written_only_while_it_is_the_block() {
    let mut files = files();
    let mut doc = fixture(CardState::Idle);
    doc.meta.depends_on = vec!["demo-0002".to_owned()];
    write(&files, &doc);

    // Claiming does not erase intent: the file said what it waits for.
    files
        .apply(&agent(), ID, &Command::claim(900, 1), "e")
        .unwrap();
    assert_eq!(load(&files).meta.depends_on, vec!["demo-0002".to_owned()]);

    // A dependency block names the card that must move first.
    let dep = CardId::parse("demo-0003").unwrap();
    files
        .apply(
            &agent(),
            ID,
            &Command::block(BlockedOn::Dependency, "waits for 0003", Some(dep), 1),
            "e",
        )
        .unwrap();
    assert_eq!(load(&files).meta.depends_on, vec!["demo-0003".to_owned()]);

    // Clearing the block consumes the dependency it named.
    files
        .apply(&Actor::Human, ID, &Command::unblock(1), "e")
        .unwrap();
    assert!(load(&files).meta.depends_on.is_empty());
}

#[test]
fn overwriting_one_card_never_touches_the_body_or_the_title() {
    let mut files = files();
    write(&files, &fixture(CardState::Idle));
    files
        .apply(&agent(), ID, &Command::claim(900, 1), "e")
        .unwrap();
    let doc = load(&files);
    assert_eq!(doc.meta.title, "demo work");
    assert_eq!(doc.body, "The prose the file owns.");
}
