//! Take and settle: claiming the longest-idle card and reclaiming lapsed leases.

use serde_json::json;

use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::render;
use crate::cli::util;
use crate::state::Command;

pub(super) fn take(
    cx: &mut Context<'_>,
    agent: Option<&str>,
    lease: i64,
    reclaim: Option<&str>,
    reason: Option<&str>,
) -> Result<(), CliError> {
    let now = cx.now;
    if reason.is_some() && reclaim.is_none() {
        return Err(CliError::Invalid(
            "--reason only means something with --reclaim: it is the text recorded for each claim cleared"
                .to_owned(),
        ));
    }
    // `--reclaim` is the act a file board needs, because no clock
    // expires a claim there. It sweeps and claims nothing, so the two
    // halves stay separable: an agent takes work, and a referee clears
    // what an agent that died left behind.
    if let Some(age) = reclaim {
        if agent.is_some() {
            return Err(CliError::Invalid(
                "--reclaim sweeps stale claims and claims nothing; run `tt take --as <agent>` to take work after it".to_owned(),
            ));
        }
        let before = util::since(age, now).map_err(|_| {
            CliError::Invalid(format!(
                "--reclaim {age}: expected an age like 30m, 12h, 7d or 2026-12-01"
            ))
        })?;
        let why = reason.map_or_else(|| format!("reclaim: claim older than {age}"), str::to_owned);
        let cleared = cx.backend.reclaim_stale(before, &why)?;
        if cx.json {
            println!(
                "{}",
                json!({
                    "before": crate::protocol::format_stamp(before),
                    "reason": why,
                    "reclaimed": cleared,
                })
            );
        } else if cleared.is_empty() {
            println!("no claim older than {age}");
        } else {
            for card in &cleared {
                println!(
                    "{} reclaimed (claimed {} ago): {why}",
                    card.id,
                    util::age(card.claimed_at, now)
                );
            }
        }
        return Ok(());
    }
    let agent = agent.ok_or_else(|| {
        CliError::Invalid(
            "take needs --as <agent>; `tt take --reclaim <age>` clears stale claims and claims nothing"
                .to_owned(),
        )
    })?;
    let actor = util::actor(agent)?;
    // A file board has no leases, so there is nothing to reclaim; the
    // cards it can take are the ones that are `idle` right now.
    let settled = if cx.backend.is_file_board() {
        Vec::new()
    } else {
        cx.backend.settle()?
    };
    let mut candidates: Vec<_> = cx
        .backend
        .all()?
        .into_iter()
        .filter(|card| card.state == "idle")
        .collect();
    // Longest untouched first: the fair thing to pick up.
    candidates.reverse();

    let event_id = cx.event_id;
    let mut claimed = None;
    for card in candidates {
        match cx.backend.apply(
            &actor,
            &card.id,
            &Command::claim(lease, card.version),
            event_id,
        ) {
            Ok(outcome) => {
                claimed = Some(outcome);
                break;
            }
            Err(CliError::Conflict { .. }) => continue,
            Err(err) => return Err(err),
        }
    }

    match claimed {
        Some(outcome) => cx.emit(&outcome, || render::outcome(&outcome, now))?,
        None => {
            if cx.json {
                println!("null");
            } else {
                println!(
                    "nothing to claim ({} lapsed lease(s) reclaimed)",
                    settled.len()
                );
            }
        }
    }
    Ok(())
}

pub(super) fn settle(cx: &mut Context<'_>) -> Result<(), CliError> {
    let settled = cx.backend.settle()?;
    let wire: Vec<crate::protocol::EventWire> = settled
        .iter()
        .map(crate::protocol::EventWire::from)
        .collect();
    let now = cx.now;
    cx.emit(&wire, || render::settled(&settled, now))?;
    Ok(())
}
