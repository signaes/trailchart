//! The wire, locked byte for byte.
//!
//! Every request variant is built from a domain command, serialized, and
//! compared with the exact JSON a deployed server parses. If a field is renamed,
//! reordered or dropped, one of these lines changes — and a CLI from a different
//! build cannot silently talk past the server.

use trailchart::protocol::CommandRequest;
use trailchart::state::{BlockedOn, CardId, Command};

/// Each command, the wire form it must produce, and whether it is human-only.
fn table() -> Vec<(Command, &'static str, bool)> {
    let dep = CardId::parse("dep-1").expect("valid card id");
    vec![
        (
            Command::claim(600, 2),
            r#"{"kind":"claim","expected_version":2,"event_id":"e1","lease":600}"#,
            false,
        ),
        (
            Command::renew(3600, 3),
            r#"{"kind":"renew","expected_version":3,"event_id":"e1","lease":3600}"#,
            false,
        ),
        (
            Command::release(Some("handing back"), 4),
            r#"{"kind":"release","expected_version":4,"event_id":"e1","reason":"handing back"}"#,
            false,
        ),
        (
            Command::block(BlockedOn::Human, "need a decision", None, 5),
            r#"{"kind":"block","expected_version":5,"event_id":"e1","on":"human","reason":"need a decision","depends_on":null}"#,
            false,
        ),
        (
            Command::block(BlockedOn::Dependency, "waiting", Some(dep), 6),
            r#"{"kind":"block","expected_version":6,"event_id":"e1","on":"dependency","reason":"waiting","depends_on":"dep-1"}"#,
            false,
        ),
        (
            Command::unblock(7),
            r#"{"kind":"unblock","expected_version":7,"event_id":"e1"}"#,
            false,
        ),
        (
            Command::done(Some("tests green"), 8),
            r#"{"kind":"done","expected_version":8,"event_id":"e1","reason":"tests green"}"#,
            false,
        ),
        (
            Command::reopen("flaky", 9),
            r#"{"kind":"reopen","expected_version":9,"event_id":"e1","reason":"flaky"}"#,
            false,
        ),
        (
            Command::human_done("did it myself", 10),
            r#"{"kind":"human_done","expected_version":10,"event_id":"e1","reason":"did it myself"}"#,
            true,
        ),
        (
            Command::verify(11),
            r#"{"kind":"verify","expected_version":11,"event_id":"e1"}"#,
            true,
        ),
        (
            Command::force_release("agent died", 12),
            r#"{"kind":"force_release","expected_version":12,"event_id":"e1","reason":"agent died"}"#,
            true,
        ),
    ]
}

#[test]
fn every_command_has_one_wire_form() {
    for (command, expected, _) in table() {
        let request = CommandRequest::from_command(&command, "e1");
        let json = serde_json::to_string(&request).expect("serializes");
        assert_eq!(json, expected, "{} on the wire", command.name());
    }
}

#[test]
fn the_wire_round_trips_back_to_the_same_command() {
    for (command, _, human_only) in table() {
        let request = CommandRequest::from_command(&command, "e1");
        let json = serde_json::to_string(&request).expect("serializes");
        let parsed: CommandRequest = serde_json::from_str(&json).expect("parses");
        assert_eq!(
            parsed,
            request,
            "{} did not survive the round trip",
            command.name()
        );

        let validated = parsed.validate().expect("valid request");
        assert_eq!(validated.event_id, "e1");
        assert_eq!(
            validated.command,
            command,
            "{} changed meaning across the wire",
            command.name()
        );
        assert_eq!(
            validated.human_only,
            human_only,
            "{} human_only flag",
            command.name()
        );
    }
}

#[test]
fn a_body_without_the_kind_is_refused() {
    let err = serde_json::from_str::<CommandRequest>(r#"{"expected_version":1,"event_id":"e"}"#);
    assert!(err.is_err(), "the tag is not optional");

    let err = serde_json::from_str::<CommandRequest>(r#"{"kind":"nope"}"#);
    assert!(err.is_err(), "an unknown verb is refused, not guessed");
}

#[test]
fn an_unknown_blocker_is_a_request_error_naming_the_options() {
    let request: CommandRequest = serde_json::from_str(
        r#"{"kind":"block","expected_version":1,"event_id":"e","on":"weather","reason":"x"}"#,
    )
    .expect("parses as a block");
    let err = request.validate().expect_err("weather is not a blocker");
    assert!(
        err.to_string().contains("human, dependency or self_pause"),
        "the message must name the legal values, got: {err}"
    );
}

#[test]
fn a_broken_dependency_id_is_refused() {
    let request: CommandRequest = serde_json::from_str(
        r#"{"kind":"block","expected_version":1,"event_id":"e","on":"dependency","reason":"x","depends_on":"not a card id!"}"#,
    )
    .expect("parses as a block");
    let err = request
        .validate()
        .expect_err("the dependency must be a card id");
    assert!(err.to_string().starts_with("depends_on: "), "got: {err}");
}
