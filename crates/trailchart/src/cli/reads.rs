//! Read verbs: show, list, status, events, log and doctor, plus the log helpers.

use std::collections::BTreeMap;

use serde_json::json;

use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::render;
use crate::cli::util;
use crate::protocol::CardView;
use crate::state::{CardEvent, CardId, CardState, EventKind};

/// Events as JSON: the epoch stays for machines, and an ISO instant rides along
/// because `1796932277` is not a date anyone can read.
fn events_json(events: &[CardEvent]) -> Vec<serde_json::Value> {
    events
        .iter()
        .map(|event| {
            let mut value = serde_json::to_value(crate::protocol::EventWire::from(event))
                .unwrap_or(serde_json::Value::Null);
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "at_iso".to_owned(),
                    serde_json::Value::String(crate::protocol::format_stamp(event.at)),
                );
            }
            value
        })
        .collect()
}

/// Prepend the creation, which the board stores on the card rather than as an
/// event: a log that starts at the first transition starts mid-sentence.
fn with_created(view: &CardView, mut events: Vec<CardEvent>) -> Result<Vec<CardEvent>, CliError> {
    if events.iter().any(|event| event.kind == EventKind::Created) {
        return Ok(events);
    }
    let card = CardId::parse(&view.id)
        .map_err(|e| CliError::Invalid(format!("card id '{}': {e}", view.id)))?;
    let created = CardEvent {
        // Not a stored record, so it has no sequence number.
        seq: None,
        card,
        kind: EventKind::Created,
        actor: "-".to_owned(),
        at: view.created_at,
        from: CardState::Idle,
        to: CardState::Idle,
        reason: None,
        version: 0,
    };
    events.push(created);
    Ok(events)
}

pub(super) fn show(cx: &mut Context<'_>, id: &str, events: u32) -> Result<(), CliError> {
    let card = cx
        .backend
        .get(id)?
        .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
    // One extra row tells us whether the history was cut short, so the
    // output can say so instead of quietly showing the last ten forever.
    let mut history = cx
        .backend
        .events(Some(id), None, None, events.saturating_add(1))?;
    let truncated = history.len() > events as usize;
    history = with_created(&card, history)?;
    // The limit counts transitions; creation is only shown when the whole
    // story fits, because `show` is the recent end of the log.
    history.truncate(events as usize);
    let now = cx.now;
    if cx.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "card": card, "events": events_json(&history) }))
                .map_err(|e| CliError::Invalid(e.to_string()))?
        );
    } else {
        println!("{}", render::card(&card, now));
        println!();
        println!("{}", render::events(&history, now));
        if truncated {
            println!("... older transitions: tt log {id}");
        }
    }
    Ok(())
}

pub(super) fn list(
    cx: &mut Context<'_>,
    state: Option<&str>,
    owner: Option<&str>,
) -> Result<(), CliError> {
    let mut views = cx.backend.all()?;
    if let Some(state) = state {
        CardState::parse(state)
            .ok_or_else(|| CliError::Invalid(format!("unknown state '{state}'")))?;
        views.retain(|view| view.state == state);
    }
    if let Some(owner) = owner {
        views.retain(|view| view.owner.as_deref() == Some(owner));
    }
    let now = cx.now;
    cx.emit(&views, || render::list(&views, now))?;
    Ok(())
}

pub(super) fn status(cx: &mut Context<'_>) -> Result<(), CliError> {
    let board = cx.backend.board()?;
    let now = cx.now;
    cx.emit(&board, || render::board(&board, now))?;
    Ok(())
}

pub(super) fn events(
    cx: &mut Context<'_>,
    card: Option<&str>,
    actor: Option<&str>,
    since: Option<&str>,
    limit: u32,
) -> Result<(), CliError> {
    if cx.backend.is_file_board() {
        return Err(CliError::Rejected(
            "file mode keeps no event log: the card is the state and git is the history, so `tt log <id>` is the record here; --db or --server keeps one"
                .to_owned(),
        ));
    }
    let now = cx.now;
    let since = since.map(|text| util::since(text, now)).transpose()?;
    let events = cx.backend.events(card, actor, since, limit)?;
    cx.emit(&events_json(&events), || render::events(&events, now))?;
    Ok(())
}

pub(super) fn log(cx: &mut Context<'_>, id: &str) -> Result<(), CliError> {
    let card = cx
        .backend
        .get(id)?
        .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
    let now = cx.now;
    if let Some(lines) = cx.backend.history(id)? {
        if cx.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&lines)
                    .map_err(|e| CliError::Invalid(e.to_string()))?
            );
        } else {
            println!("{}", lines.join("\n"));
        }
    } else {
        // Zero is "every row": a log that ends without saying so is a lie.
        let events = with_created(&card, cx.backend.events(Some(id), None, None, 0)?)?;
        if cx.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&events_json(&events))
                    .map_err(|e| CliError::Invalid(e.to_string()))?
            );
        } else {
            println!("{}", render::history(&events, now));
        }
    }
    Ok(())
}

pub(super) fn doctor(cx: &mut Context<'_>) -> Result<(), CliError> {
    let all = cx.backend.all()?;
    let file_board = cx.backend.is_file_board();
    // A database or a server has no repository hook, so the line is absent
    // there instead of claiming one is missing.
    let hook = if file_board {
        Some(crate::cli::hooks::inspect(std::path::Path::new("."))?)
    } else {
        None
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for card in &all {
        *counts.entry(card.state.clone()).or_default() += 1;
    }
    if cx.json {
        println!(
            "{}",
            json!({
                "target": cx.backend.describe(),
                // A file board has no database; printing the default
                // path would suggest one was opened.
                "db": if file_board { serde_json::Value::Null } else { json!(cx.db.display().to_string()) },
                "hooks": hook.as_ref().map(|state| state.word()),
                "cards": all.len(),
                "by_state": counts,
            })
        );
    } else {
        println!("target: {}", cx.backend.describe());
        if !file_board {
            println!("db:     {}", cx.db.display());
        }
        if let Some(state) = &hook {
            println!("hooks:  {}", state.describe());
        }
        println!("cards:  {}", all.len());
        for (state, count) in counts {
            println!("  {state}: {count}");
        }
    }
    Ok(())
}
