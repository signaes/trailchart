//! The push verb: reconcile the files' declared state with the board.

use std::path::Path;

use serde_json::json;

use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::file_scope::{projects_to_touch, require_repo};
use crate::cli::repo;
use crate::cli::util;
use crate::protocol::CardView;
use crate::state::{AgentId, BlockedOn, CardId, CardState, Decision, Intent, reconcile};

pub(super) fn run(cx: &mut Context<'_>, dir: Option<&Path>, agent: &str) -> Result<(), CliError> {
    let repo = repo::locate(dir)?;
    require_repo(&repo)?;
    if cx.backend.is_file_board() {
        // Nothing is derived on the other side: state, owner, attempts
        // and acceptance are all in the file already. A no-op that says
        // so is what a script running `push` after every edit needs.
        if cx.json {
            println!(
                "{}",
                json!({ "sent": 0, "settled": 0, "stuck": Vec::<String>::new() })
            );
        } else {
            println!("nothing to push: the files are the board");
        }
        return Ok(());
    }
    let actor = util::actor(agent)?;
    let (mut sent, mut settled) = (0, 0);
    let mut stuck = Vec::new();
    for slug in projects_to_touch(&repo, cx.backend.project())? {
        let project = repo.load(&slug)?;
        for doc in &project.cards {
            let Some(view) = cx.backend.get(&doc.meta.id)? else {
                stuck.push(format!(
                    "{}: not on the board; run `tt import`",
                    doc.meta.id
                ));
                continue;
            };
            let board = snapshot(&view)?;
            let why = format!("pushed from trailchart/{slug}/{}", doc.meta.id);
            let intent = Intent {
                state: doc.meta.state,
                blocked_on: doc.meta.blocked_on.as_deref().and_then(BlockedOn::parse),
                blocked_reason: doc.meta.blocked_reason.as_deref(),
                // One id travels; a file naming several contributes the
                // first, and `check` has already refused malformed ones.
                depends_on: doc
                    .meta
                    .depends_on
                    .first()
                    .and_then(|id| CardId::parse(id.clone()).ok()),
                lease: 1800,
                why: &why,
            };
            match reconcile(&intent, &board, &actor) {
                Decision::Settled => settled += 1,
                Decision::Send(command) => {
                    // Deterministic per (card, from, to): a retry after a
                    // timeout replays instead of applying twice.
                    let event_id = format!(
                        "push:{}:{}->{}",
                        doc.meta.id,
                        board.state.as_str(),
                        doc.meta.state.as_str()
                    );
                    cx.backend
                        .apply(&actor, &doc.meta.id, &command, &event_id)?;
                    sent += 1;
                }
                Decision::Stuck(why) => stuck.push(format!("{}: {why}", doc.meta.id)),
            }
        }
    }
    if cx.json {
        println!(
            "{}",
            json!({ "sent": sent, "settled": settled, "stuck": stuck })
        );
    } else {
        println!("pushed {sent} cards, {settled} already settled");
    }
    if !stuck.is_empty() {
        return Err(CliError::Rejected(stuck.join("\n")));
    }
    Ok(())
}

/// The three facts reconciliation needs, read off a wire view.
fn snapshot(view: &CardView) -> Result<crate::state::Snapshot, CliError> {
    let state = CardState::parse(&view.state).ok_or_else(|| {
        CliError::Rejected(format!(
            "card '{}' has unknown state '{}'",
            view.id, view.state
        ))
    })?;
    let owner = view
        .owner
        .as_ref()
        .map(|name| AgentId::parse(name.clone()))
        .transpose()
        .map_err(|e| CliError::Rejected(format!("card '{}': {e}", view.id)))?;
    Ok(crate::state::Snapshot {
        state,
        owner,
        version: view.version,
    })
}
