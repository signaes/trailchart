//! The manifest format: golden bytes, a round trip, and the two refusals that
//! make `version` worth carrying.
//!
//! The bytes are the contract. A manifest is somebody's repository, and the only
//! thing that keeps a rewrite from churning a diff is that one canonical form
//! comes out of `render`.

use trailchart::protocol::{BoardFile, FORMAT_VERSION};

const BOARD: &str = "\
version = 1
slug = \"demo\"
title = \"Demo\"
";

const BOARD_WITH_DESCRIPTION: &str = "\
version = 1
slug = \"demo\"
title = \"Demo\"
description = \"One person's work, the board's memory.\"
";

#[test]
fn a_manifest_renders_to_exactly_these_bytes() {
    assert_eq!(BoardFile::new("demo", "Demo").render().unwrap(), BOARD);
}

#[test]
fn the_version_comes_first_so_a_reader_meets_it_before_it_needs_it() {
    let first = BOARD.lines().next().unwrap();
    assert_eq!(
        first,
        format!("version = {FORMAT_VERSION}"),
        "the format says which format it is on line one"
    );
}

#[test]
fn a_description_follows_title_and_an_absent_one_leaves_no_key_behind() {
    let mut file = BoardFile::new("demo", "Demo");
    assert!(!BOARD.contains("description"));
    file.description = Some("One person's work, the board's memory.".to_owned());
    assert_eq!(file.render().unwrap(), BOARD_WITH_DESCRIPTION);

    let parsed = BoardFile::parse(BOARD_WITH_DESCRIPTION).unwrap();
    assert_eq!(parsed, file);
}

#[test]
fn the_manifest_round_trips_without_a_single_byte_changing() {
    let parsed = BoardFile::parse(BOARD).expect("the golden file parses");
    assert_eq!(parsed, BoardFile::new("demo", "Demo"));
    assert_eq!(parsed.render().unwrap(), BOARD, "render(parse(x)) == x");
}

#[test]
fn a_manifest_without_a_version_is_refused_and_names_the_version_this_build_knows() {
    let err = BoardFile::parse("slug = \"demo\"\ntitle = \"Demo\"\n")
        .expect_err("an unversioned manifest is not 'version 1 by default'");
    let message = err.to_string();
    assert!(
        message.contains(&format!("version {FORMAT_VERSION}")),
        "the refusal names the format this build understands: {message}"
    );
    assert!(
        message.contains("no version"),
        "the refusal says what is wrong: {message}"
    );
}

#[test]
fn a_version_this_build_does_not_know_is_refused_rather_than_half_read() {
    let err = BoardFile::parse("version = 2\nslug = \"demo\"\ntitle = \"Demo\"\n")
        .expect_err("a newer format is not guessed at");
    let message = err.to_string();
    assert!(message.contains("version 2"), "{message}");
    assert!(
        message.contains(&format!("version {FORMAT_VERSION}")),
        "the refusal names the format this build understands: {message}"
    );
}

#[test]
fn a_manifest_with_no_slug_is_a_parse_error_not_a_manifest() {
    assert!(BoardFile::parse("version = 1\ntitle = \"Demo\"\n").is_err());
}

#[test]
fn check_says_when_the_slug_and_the_directory_disagree() {
    let problems = BoardFile::new("demo", "Demo").check("other");
    assert_eq!(
        problems,
        vec!["slug is 'demo' but the directory is 'other'; rename one of them".to_owned()]
    );
    assert!(BoardFile::new("demo", "Demo").check("demo").is_empty());
}
