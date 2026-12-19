//! The card file format: golden bytes, round trips, and the guards that make a
//! hand-edited card safe to trust.

use trailchart::protocol::{CardDoc, CardMeta, DocError, format_stamp, parse_stamp};
use trailchart::state::CardState;

const CARD: &str = "\
+++
id = \"demo-0007\"
title = \"Fold the 404 message into the protocol crate\"
state = \"idle\"
created = \"2026-12-10T11:00:00Z\"
+++

The remote backend prints the message twice: `no card 'no card 'x''`.

## Acceptance

- `tt show does-not-exist` prints one pair of quotes.
";

fn doc() -> CardDoc {
    CardDoc {
        meta: CardMeta {
            id: "demo-0007".to_owned(),
            title: "Fold the 404 message into the protocol crate".to_owned(),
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
        body: "The remote backend prints the message twice: `no card 'no card 'x''`.\n\n\
               ## Acceptance\n\n\
               - `tt show does-not-exist` prints one pair of quotes."
            .to_owned(),
    }
}

#[test]
fn a_card_renders_to_exactly_these_bytes() {
    assert_eq!(doc().render().unwrap(), CARD);
}

#[test]
fn the_file_round_trips_without_a_single_byte_changing() {
    let parsed = CardDoc::parse(CARD).expect("the golden file parses");
    assert_eq!(
        parsed,
        doc(),
        "parsing the golden file must give the same card"
    );
    assert_eq!(parsed.render().unwrap(), CARD, "render(parse(x)) == x");
}

#[test]
fn every_field_survives_a_round_trip() {
    let mut full = doc();
    full.meta.state = CardState::Blocked;
    full.meta.owner = Some("hermes".to_owned());
    full.meta.attempts = 3;
    full.meta.blocked_on = Some("dependency".to_owned());
    full.meta.blocked_reason = Some("which host?".to_owned());
    full.meta.depends_on = vec!["demo-0003".to_owned(), "demo-0001".to_owned()];
    full.meta.verified_at = None;

    let rendered = full.render().unwrap();
    assert!(rendered.contains("attempts = 3"), "{rendered}");
    assert!(
        rendered.contains("depends_on = [\"demo-0003\", \"demo-0001\"]"),
        "{rendered}"
    );
    assert_eq!(CardDoc::parse(&rendered).unwrap(), full);
    assert!(full.check("demo").is_empty(), "{:?}", full.check("demo"));
}

#[test]
fn a_fence_inside_the_prose_is_just_prose() {
    let mut with_fence = doc();
    with_fence.body = "Before.\n+++\nAfter.".to_owned();
    let rendered = with_fence.render().unwrap();
    assert_eq!(CardDoc::parse(&rendered).unwrap(), with_fence);
}

#[test]
fn a_file_without_front_matter_is_refused_with_a_usable_message() {
    let err = CardDoc::parse("# Just markdown\n").unwrap_err();
    assert_eq!(err, DocError::NoFrontMatter);
    assert!(
        err.to_string().contains("LF"),
        "the message must name the usual cause: {err}"
    );
}

#[test]
fn an_unclosed_front_matter_is_refused() {
    let err = CardDoc::parse("+++\nid = \"demo-1\"\n").unwrap_err();
    assert_eq!(err, DocError::UnclosedFrontMatter);
}

#[test]
fn a_typo_in_the_state_is_caught_by_name() {
    let err = CardDoc::parse("+++\nid = \"demo-1\"\ntitle = \"x\"\nstate = \"doing\"\ncreated = \"2026-12-10T11:00:00Z\"\n+++\n")
        .unwrap_err();
    assert!(matches!(err, DocError::Meta(_)), "{err:?}");
    assert!(err.to_string().contains("doing"), "{err}");
}

#[test]
fn a_claim_instant_is_written_and_only_belongs_to_in_progress() {
    let mut claimed = doc();
    claimed.meta.state = CardState::InProgress;
    claimed.meta.owner = Some("hermes".to_owned());
    claimed.meta.claimed_at = Some("2026-12-10T12:00:00Z".to_owned());

    let rendered = claimed.render().unwrap();
    assert!(
        rendered.contains("claimed_at = \"2026-12-10T12:00:00Z\""),
        "{rendered}"
    );
    assert_eq!(CardDoc::parse(&rendered).unwrap(), claimed);

    // The same instant on an idle card is a leftover claim, not a fact.
    let mut idle = claimed;
    idle.meta.state = CardState::Idle;
    idle.meta.owner = None;
    assert!(
        idle.check("demo")
            .iter()
            .any(|problem| problem.contains("claimed_at")),
        "{:?}",
        idle.check("demo")
    );
}

#[test]
fn check_catches_a_dependency_block_with_nothing_to_wait_for() {
    let mut broken = doc();
    broken.meta.state = CardState::Blocked;
    broken.meta.blocked_on = Some("dependency".to_owned());
    broken.meta.blocked_reason = Some("waiting".to_owned());
    let problems = broken.check("demo");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("names no card"), "{problems:?}");
}

#[test]
fn check_catches_a_card_in_the_wrong_project() {
    let problems = doc().check("other");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("trailchart/other/"), "{problems:?}");
}

#[test]
fn check_catches_an_empty_title_and_a_bare_block() {
    let mut broken = doc();
    broken.meta.title = "   ".to_owned();
    broken.meta.state = CardState::Blocked;
    let problems = broken.check("demo");
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("title is empty")));
    assert!(problems.iter().any(|p| p.contains("blocked_on")));
    assert!(problems.iter().any(|p| p.contains("blocked_reason")));
}

#[test]
fn check_catches_acceptance_of_work_that_is_not_done() {
    let mut broken = doc();
    broken.meta.verified_at = Some("2026-12-10T12:00:00Z".to_owned());
    let problems = broken.check("demo");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("not done"), "{problems:?}");
}

#[test]
fn check_catches_acceptance_that_predates_creation() {
    // Verified at 10:00, created at 11:00: the two facts contradict each other,
    // and a reviewer reading the diff cannot tell which one to trust.
    let mut broken = doc();
    broken.meta.state = CardState::Done;
    broken.meta.verified_at = Some("2026-12-10T10:00:00Z".to_owned());
    let problems = broken.check("demo");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("2026-12-10T10:00:00Z")
            && problems[0].contains("2026-12-10T11:00:00Z"),
        "the message must name both instants: {problems:?}"
    );

    // The same instant is the boundary, not a violation: a card accepted the
    // second it was created is unusual but not contradictory.
    let mut same = doc();
    same.meta.state = CardState::Done;
    same.meta.verified_at = Some("2026-12-10T11:00:00Z".to_owned());
    assert_eq!(same.check("demo"), Vec::<String>::new());

    // And an unparseable instant is reported once, as a bad instant, not twice.
    let mut unreadable = doc();
    unreadable.meta.verified_at = Some("yesterday".to_owned());
    let problems = unreadable.check("demo");
    assert!(
        !problems.iter().any(|p| p.contains("predates")),
        "an unreadable stamp is not an ordering problem: {problems:?}"
    );
}

#[test]
fn check_catches_a_bad_timestamp_and_a_bad_dependency() {
    let mut broken = doc();
    broken.meta.created = "yesterday".to_owned();
    broken.meta.depends_on = vec!["NOT A CARD".to_owned()];
    let problems = broken.check("demo");
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().any(|p| p.contains("YYYY-MM-DDTHH:MM:SSZ")));
    assert!(problems.iter().any(|p| p.contains("depends_on")));
}

#[test]
fn a_card_file_with_review_fields_writes_and_reads_back_byte_identically() {
    let mut reviewed = doc();
    reviewed.meta.state = CardState::Done;
    reviewed.meta.owner = Some("hermes".to_owned());
    reviewed.meta.attempts = 1;
    reviewed.meta.reviewed_by = Some("opencode".to_owned());
    reviewed.meta.reviewed_at = Some("2026-12-10T12:00:00Z".to_owned());
    reviewed.meta.reviewed_version = Some(3);
    reviewed.meta.evidence =
        Some("ran: cargo test; read: the diff; not checked: the deploy".to_owned());

    let rendered = reviewed.render().unwrap();
    assert!(
        rendered.contains("reviewed_by = \"opencode\""),
        "{rendered}"
    );
    assert!(
        rendered.contains("reviewed_at = \"2026-12-10T12:00:00Z\""),
        "{rendered}"
    );
    assert!(rendered.contains("reviewed_version = 3"), "{rendered}");
    assert!(
        rendered
            .contains("evidence = \"ran: cargo test; read: the diff; not checked: the deploy\""),
        "{rendered}"
    );

    let parsed = CardDoc::parse(&rendered).expect("the reviewed file parses");
    assert_eq!(
        parsed, reviewed,
        "every review field survives the round trip"
    );
    assert_eq!(
        parsed.render().unwrap(),
        rendered,
        "render(parse(x)) == x for a reviewed card"
    );
    assert!(
        reviewed.check("demo").is_empty(),
        "{:?}",
        reviewed.check("demo")
    );
}

#[test]
fn check_catches_review_fields_on_a_card_that_is_not_done_and_half_a_review() {
    let mut broken = doc();
    broken.meta.reviewed_by = Some("opencode".to_owned());
    broken.meta.reviewed_at = Some("2026-12-10T12:00:00Z".to_owned());
    broken.meta.reviewed_version = Some(1);
    broken.meta.evidence = Some("ran: tests".to_owned());
    let problems = broken.check("demo");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("not done"), "{problems:?}");

    let mut half = doc();
    half.meta.state = CardState::Done;
    half.meta.reviewed_by = Some("opencode".to_owned());
    let problems = half.check("demo");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("needs reviewed_by"), "{problems:?}");
}

#[test]
fn stamps_round_trip_across_the_calendar() {
    // Every day from 1970 to 2100, plus awkward instants around epoch and the
    // leap years that trip hand-rolled conversions.
    let mut checked = 0;
    for day in 0..47_500 {
        let secs = day * 86_400;
        let text = format_stamp(secs);
        assert_eq!(parse_stamp(&text), Some(secs), "{text}");
        checked += 1;
    }
    assert!(checked > 40_000);
    for secs in [
        0,
        1,
        -1,
        951_782_400,
        1_709_251_199,
        4_102_444_799,
        -2_208_988_800,
    ] {
        let text = format_stamp(secs);
        assert_eq!(parse_stamp(&text), Some(secs), "{text}");
    }
    assert_eq!(format_stamp(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_stamp(1_700_000_000), "2023-11-14T22:13:20Z");
}

#[test]
fn an_impossible_date_is_refused_rather_than_normalised() {
    assert_eq!(parse_stamp("2026-02-30T00:00:00Z"), None);
    assert_eq!(parse_stamp("2026-13-01T00:00:00Z"), None);
    assert_eq!(parse_stamp("2026-12-10T24:00:00Z"), None);
    assert_eq!(
        parse_stamp("2026-12-10 11:00:00Z"),
        None,
        "the T is required"
    );
    assert_eq!(
        parse_stamp("2026-12-10T11:00:00"),
        None,
        "the Z is required"
    );
}

#[test]
fn done_evidence_is_appended_once_and_never_duplicated() {
    let mut card = doc();
    assert!(card.record_done_evidence("check.sh 0; e2e 0"));
    assert!(
        card.body.ends_with("## Done evidence\n\ncheck.sh 0; e2e 0"),
        "{}",
        card.body
    );
    assert!(
        !card.record_done_evidence("a second reason"),
        "a second close must not append a second section"
    );
    assert_eq!(card.body.matches("## Done evidence").count(), 1);

    let mut empty = doc();
    empty.body = String::new();
    assert!(empty.record_done_evidence("  only this  "));
    assert_eq!(empty.body, "## Done evidence\n\nonly this");

    let mut authored = doc();
    authored.body = "prose\n\n## Done evidence - hermes\n\nmine".to_owned();
    assert!(
        !authored.record_done_evidence("another"),
        "an authored section with an author suffix is still that section"
    );
    assert_eq!(authored.body, "prose\n\n## Done evidence - hermes\n\nmine");

    assert!(
        !doc().record_done_evidence("   "),
        "whitespace is not evidence"
    );
}
