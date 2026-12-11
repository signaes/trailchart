//! The CLI must expose every verb the state machine knows.
//!
//! `Command::ALL_NAMES` is the machine's own list of verbs. If one is added
//! there and not routed through the CLI, agents silently lose the ability to run
//! it; this test turns that into a red build instead of a discovery in
//! production.

use std::process::Command as Process;

use trailchart::state::Command as Domain;

/// The subcommands `tt --help` lists, in order.
///
/// The section runs from `Commands:` to the first line that starts at column
/// zero, so a later `Options:` block cannot leak in.
fn listed_subcommands() -> Vec<String> {
    let output = Process::new(env!("CARGO_BIN_EXE_tt"))
        .arg("--help")
        .output()
        .expect("tt --help must run");
    assert!(output.status.success(), "tt --help must succeed");

    let help = String::from_utf8(output.stdout).expect("help is utf-8");
    let (_, after) = help
        .split_once("Commands:")
        .expect("the top-level help has a Commands section");

    after
        .lines()
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| line.starts_with(char::is_whitespace))
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_parser_reads_the_section_it_claims_to() {
    // A parser that silently returns nothing would make the test below vacuous.
    let listed = listed_subcommands();
    assert!(
        listed.len() >= 10,
        "expected the whole command list, got {listed:?}"
    );
    for anchor in ["claim", "renew", "done", "take", "status"] {
        assert!(
            listed.iter().any(|name| name == anchor),
            "the help parser missed '{anchor}' in {listed:?}"
        );
    }
}

#[test]
fn every_state_verb_is_a_cli_subcommand() {
    let listed = listed_subcommands();
    for verb in Domain::ALL_NAMES {
        assert!(
            listed.iter().any(|name| name == verb),
            "the state machine knows '{verb}' but `tt --help` does not list it (listed: {listed:?})"
        );
    }
}
