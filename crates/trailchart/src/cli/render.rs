//! Human output. JSON goes straight from the types; this is for eyes.

use std::fmt::Write as _;

use crate::state::{CardEvent, EventKind};
use crate::store::{Board, CardView, Outcome, Project, TokenRow};

use crate::cli::util;

const ID: usize = 24;
const STATE: usize = 12;
const OWNER: usize = 10;

/// One card, with everything that matters about its current shape.
pub fn card(view: &CardView, now: i64) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{}  {}  v{}", view.id, view.state, view.version);
    let _ = writeln!(out, "project {}", view.project);
    let _ = writeln!(out, "title   {}", view.title);
    if let Some(body) = &view.body {
        let _ = writeln!(out, "body    {body}");
    }
    let _ = writeln!(out, "owner   {}", view.owner.as_deref().unwrap_or("-"));
    if let Some(by) = &view.reviewed_by
        && view.is_review_current()
    {
        let _ = writeln!(
            out,
            "review  {by} v{}  {}",
            view.reviewed_version.unwrap_or_default(),
            view.evidence.as_deref().unwrap_or("-")
        );
    }
    let _ = writeln!(
        out,
        "attempts {}  reopens {}  age {}",
        view.attempts,
        view.reopens,
        util::age(view.updated_at, now)
    );
    if let Some(note) = status_note(view) {
        let _ = writeln!(out, "note    {note}");
    }
    out.trim_end().to_owned()
}

/// A table of cards.
pub fn list(views: &[CardView], now: i64) -> String {
    if views.is_empty() {
        return "no cards".to_owned();
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<ID$} {:<STATE$} {:<OWNER$} {:>7}  TITLE",
        "ID", "STATE", "OWNER", "AGE"
    );
    for view in views {
        let _ = writeln!(
            out,
            "{:<ID$} {:<STATE$} {:<OWNER$} {:>7}  {}",
            view.id,
            view.state,
            view.owner.as_deref().unwrap_or("-"),
            util::age(view.updated_at, now),
            view.title
        );
    }
    out.trim_end().to_owned()
}

/// One line per project, with how many cards it holds.
pub fn projects(list: &[Project]) -> String {
    if list.is_empty() {
        return "no projects".to_owned();
    }
    let width = list.iter().map(|p| p.slug.len()).max().unwrap_or(0);
    let mut out = String::new();
    for project in list {
        let _ = writeln!(
            out,
            "{:<width$}  {:>3}  {}",
            project.slug, project.cards, project.title
        );
    }
    out.trim_end().to_owned()
}

/// The board, in the order a human should look at it.
pub fn board(board: &Board, now: i64) -> String {
    let mut out = String::new();
    let sections: [(&str, &Vec<CardView>); 6] = [
        ("NEEDS YOU", &board.needs_you),
        ("REVIEW", &board.review),
        ("OFF TRAIL", &board.off_trail),
        ("IN PROGRESS", &board.in_progress),
        ("IDLE", &board.idle),
        ("DONE", &board.done),
    ];
    for (title, cards) in sections {
        if cards.is_empty() {
            continue;
        }
        let _ = writeln!(out, "{title} ({})", cards.len());
        for view in cards {
            let _ = writeln!(
                out,
                "  {:<ID$} {:<OWNER$} {:>7}  {}{}",
                view.id,
                view.owner.as_deref().unwrap_or("-"),
                util::age(view.updated_at, now),
                view.title,
                status_note(view)
                    .map(|note| format!("  ({note})"))
                    .unwrap_or_default()
            );
        }
        out.push('\n');
    }
    if out.is_empty() {
        return "board is empty".to_owned();
    }
    out.trim_end().to_owned()
}

/// One card's whole history: when, how long it stayed in the state it left, what
/// happened, who did it. Newest first, because that is what you read first.
pub fn history(events: &[CardEvent], now: i64) -> String {
    if events.is_empty() {
        return "no transitions yet".to_owned();
    }
    let mut out = String::new();
    for (index, event) in events.iter().enumerate() {
        // The gap to the transition before this one is the time spent in the
        // state being left; the oldest event has nothing to compare against.
        let stayed = events
            .get(index + 1)
            .map(|older| util::span(older.at, event.at))
            .unwrap_or_else(|| "-".to_owned());
        let reason = event
            .reason
            .as_ref()
            .map(|reason| format!("  ({reason})"))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "{}  {:>8}  {:<7} {:<15} {:<26} {:<15} {:>7}{reason}",
            crate::protocol::format_stamp(event.at),
            // `#-` for the synthesized creation: it is not a stored record.
            event
                .seq
                .map(|seq| format!("#{seq}"))
                .unwrap_or_else(|| "#-".to_owned()),
            util::age(event.at, now),
            event.kind.as_str(),
            // Nothing precedes creation, so there is no state to leave.
            if event.kind == EventKind::Created {
                "- -> idle".to_owned()
            } else {
                format!("{} -> {}", event.from.as_str(), event.to.as_str())
            },
            event.actor,
            stayed
        );
    }
    out.trim_end().to_owned()
}

/// Recent events, newest first.
pub fn events(events: &[CardEvent], now: i64) -> String {
    if events.is_empty() {
        return "no events".to_owned();
    }
    let mut out = String::new();
    for event in events {
        let _ = writeln!(
            out,
            "{:>7}  {:<ID$} {:<16} {:<16} {} -> {}{}",
            util::age(event.at, now),
            event.card.to_string(),
            event.kind.as_str(),
            event.actor,
            event.from.as_str(),
            event.to.as_str(),
            event
                .reason
                .as_ref()
                .map(|reason| format!("  ({reason})"))
                .unwrap_or_default()
        );
    }
    out.trim_end().to_owned()
}

/// The leases a `settle` reclaimed. Silence would look like success.
pub fn settled(events: &[CardEvent], now: i64) -> String {
    if events.is_empty() {
        return "nothing to reclaim".to_owned();
    }
    let mut out = format!("reclaimed {} lapsed lease(s)\n", events.len());
    for event in events {
        let _ = writeln!(
            out,
            "  {:<ID$} {:>7}  {} -> {} (v{})",
            event.card.to_string(),
            util::age(event.at, now),
            event.from.as_str(),
            event.to.as_str(),
            event.version
        );
    }
    out.trim_end().to_owned()
}

/// What one command did.
pub fn outcome(outcome: &Outcome, now: i64) -> String {
    let view = &outcome.card;
    let mut out = format!(
        "{}: {} -> {} (v{})",
        view.id, outcome.event.kind, view.state, view.version
    );
    if let Some(note) = status_note(view) {
        let _ = write!(out, "  [{note}]");
    }
    let _ = write!(out, "  {}", util::age(view.updated_at, now));
    if outcome.replayed {
        out.push_str("  (already applied)");
    }
    out
}

/// Tokens by handle: who owns them, where they apply, and whether they can still
/// authenticate. The handle names a row; it is not a credential.
pub fn tokens(rows: &[TokenRow], now: i64) -> String {
    if rows.is_empty() {
        return "no tokens".to_owned();
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<8}  {:<11} {:<6} {:<8} {:>8}  STATE",
        "HANDLE", "AGENT", "SCOPE", "PROJECT", "CREATED"
    );
    for row in rows {
        let _ = writeln!(
            out,
            "{:<8}  {:<11} {:<6} {:<8} {:>8}  {}",
            row.handle,
            row.agent,
            row.scope,
            row.project.as_deref().unwrap_or("-"),
            util::age(row.created_at, now),
            if row.active { "live" } else { "revoked" }
        );
    }
    out.push_str(
        "\nthe handle is the first 8 hex characters of the hash: an identifier, not a secret\n",
    );
    out.trim_end().to_owned()
}

fn status_note(view: &CardView) -> Option<String> {
    if let Some(on) = &view.blocked_on {
        let reason = view.blocked_reason.as_deref().unwrap_or("");
        return Some(if reason.is_empty() {
            format!("blocked on {on}")
        } else {
            format!("blocked on {on}: {reason}")
        });
    }
    if view.state == "done" && view.verified_at.is_none() {
        if view.is_review_current() {
            let by = view.reviewed_by.as_deref().unwrap_or("-");
            return Some(format!("reviewed by {by}; awaiting verification"));
        }
        return Some("awaiting verification".to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{CardEvent, CardId, CardState, EventKind};

    fn event(
        at: i64,
        kind: EventKind,
        from: CardState,
        to: CardState,
        reason: Option<&str>,
    ) -> CardEvent {
        CardEvent {
            seq: Some(1),
            card: CardId::parse("demo-0001").unwrap(),
            kind,
            actor: "agent:hermes".to_owned(),
            at,
            from,
            to,
            reason: reason.map(str::to_owned),
            version: 2,
        }
    }

    #[test]
    fn history_says_when_how_long_and_who() {
        let now = 1_700_000_000;
        // Newest first, as the store returns them.
        let events = vec![
            event(
                now - 60,
                EventKind::Completed,
                CardState::InProgress,
                CardState::Done,
                Some("shipped"),
            ),
            event(
                now - 3_660,
                EventKind::Claimed,
                CardState::Idle,
                CardState::InProgress,
                None,
            ),
        ];
        let rendered = history(&events, now);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 2);
        // Absolute instant first: the log is evidence, not a vibe.
        assert!(lines[0].starts_with("2023-11-14T22:12:20Z"), "{}", lines[0]);
        assert!(lines[0].contains("1m"), "{}", lines[0]);
        assert!(lines[0].contains("done -> done") || lines[0].contains("in_progress -> done"));
        assert!(lines[0].contains("agent:hermes"));
        assert!(lines[0].contains("(shipped)"));
        // One hour spent in_progress: the gap to the older event.
        assert!(lines[0].contains("1h  (shipped)"), "{}", lines[0]);
        // The oldest transition has nothing to measure against.
        assert!(lines[1].trim_end().ends_with('-'), "{}", lines[1]);
    }

    #[test]
    fn creation_opens_the_story_without_a_state_before_it() {
        let now = 1_700_000_000;
        let events = vec![
            event(
                now - 3_600,
                EventKind::Claimed,
                CardState::Idle,
                CardState::InProgress,
                None,
            ),
            CardEvent {
                kind: EventKind::Created,
                at: now - 7_300,
                version: 0,
                ..event(
                    now - 7_300,
                    EventKind::Created,
                    CardState::Idle,
                    CardState::Idle,
                    None,
                )
            },
        ];
        let lines: Vec<String> = history(&events, now).lines().map(str::to_owned).collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("created"), "{}", lines[1]);
        // Nothing precedes creation, so there is no state to leave…
        assert!(lines[1].contains("- -> idle"), "{}", lines[1]);
        // …and the first real transition is measured from the beginning.
        assert!(lines[0].contains("1h01m"), "{}", lines[0]);
    }

    #[test]
    fn an_empty_history_says_so() {
        assert_eq!(history(&[], 1_700_000_000), "no transitions yet");
    }
}
