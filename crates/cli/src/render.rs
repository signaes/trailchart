//! Human output. JSON goes straight from the types; this is for eyes.

use std::fmt::Write as _;

use trailchart_state::CardEvent;
use trailchart_store::{Board, CardView, Outcome, Project, TokenRow};

use crate::util;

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

/// Tokens without their secrets.
pub fn tokens(rows: &[TokenRow], now: i64) -> String {
    if rows.is_empty() {
        return "no tokens".to_owned();
    }
    let mut out = String::new();
    for row in rows {
        let _ = writeln!(
            out,
            "{:<12} {:<6} created {:>7}  {}",
            row.agent,
            row.scope,
            util::age(row.created_at, now),
            if row.active { "active" } else { "revoked" }
        );
    }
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
        return Some("awaiting verification".to_owned());
    }
    None
}
