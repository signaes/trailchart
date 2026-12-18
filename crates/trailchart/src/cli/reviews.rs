//! Review verbs: annotate or reject finished work, and aggregate what reviews say.

use std::collections::BTreeMap;

use serde_json::json;

use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::render;
use crate::cli::util;
use crate::protocol::CardView;
use crate::state::{Actor, Command};

pub(super) fn review(
    cx: &mut Context<'_>,
    id: &str,
    agent: &str,
    evidence: Option<&str>,
    reject: bool,
    reason: Option<&str>,
    version: Option<u64>,
) -> Result<(), CliError> {
    let reviewer = match util::actor(agent)? {
        Actor::Agent(id) => id,
        _ => {
            return Err(CliError::Invalid(
                "review is an agent verb: pass --as <agent>; a human accepts work with `tt verify`"
                    .to_owned(),
            ));
        }
    };
    let expected = cx.expected_version(id, version)?;
    let event_id = cx.event_id;
    let now = cx.now;
    let outcome = if reject {
        let reason = reason.unwrap_or_default();
        if reason.trim().is_empty() {
            return Err(CliError::Invalid(
                "review --reject requires a non-empty --reason".to_owned(),
            ));
        }
        cx.backend
            .reject_review(&reviewer, id, expected, reason, event_id)?
    } else {
        let evidence = evidence.unwrap_or_default();
        if evidence.trim().is_empty() {
            return Err(CliError::Invalid(
                "review requires a non-empty --evidence (what was run, what was read, what was not checked)"
                    .to_owned(),
            ));
        }
        cx.backend
            .review(&reviewer, id, expected, evidence, event_id)?
    };
    cx.emit(&outcome, || render::outcome(&outcome, now))?;
    Ok(())
}

pub(super) fn audit(cx: &mut Context<'_>) -> Result<(), CliError> {
    let mut by_reviewer: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for view in cx.backend.all()? {
        let Some(who) = view.reviewed_by.as_deref() else {
            continue;
        };
        // Provenance, not currency: an accepted card keeps the reviewer who was
        // leaned on, and that is the number worth counting.
        let entry = by_reviewer.entry(who.to_owned()).or_default();
        entry.0 += 1;
        if view.verified_at.is_some() {
            entry.1 += 1;
        }
    }
    if cx.json {
        let rows: Vec<_> = by_reviewer
            .iter()
            .map(|(who, (reviewed, accepted))| {
                json!({ "reviewer": who, "reviewed": reviewed, "accepted": accepted,
                        "pending": reviewed - accepted })
            })
            .collect();
        println!("{}", json!({ "reviewers": rows }));
    } else if by_reviewer.is_empty() {
        println!("no card carries a current review");
    } else {
        for (who, (reviewed, accepted)) in &by_reviewer {
            println!(
                "{who:24} {reviewed:>3} reviewed  {accepted:>3} accepted  {:>3} pending",
                reviewed - accepted
            );
        }
        println!(
            "a snapshot, not a rate: a review a later transition voided left no \
             trace on the card, so agreement needs the event log (db or server)"
        );
    }
    Ok(())
}

pub(super) fn accept(
    cx: &mut Context<'_>,
    older_than: Option<&str>,
    reviewed_by: Option<&str>,
    yes: bool,
) -> Result<(), CliError> {
    let now = cx.now;
    let cutoff = match older_than {
        Some(text) => Some(util::since(text, now)?),
        None => None,
    };
    // A review that is not current is not a review: the card moved after it was
    // read, so accepting it would accept something nobody looked at.
    let chosen: Vec<CardView> = cx
        .backend
        .all()?
        .into_iter()
        .filter(|view| view.state == "done" && view.is_review_current())
        .filter(|view| match reviewed_by {
            Some(who) => view.reviewed_by.as_deref() == Some(who),
            None => true,
        })
        .filter(|view| match cutoff {
            Some(cut) => view.updated_at <= cut,
            None => true,
        })
        .collect();
    if !yes {
        for view in &chosen {
            println!(
                "{}  reviewed by {}  {}",
                view.id,
                view.reviewed_by.as_deref().unwrap_or("-"),
                view.title
            );
        }
        println!(
            "{} card(s) would be accepted; re-run with --yes",
            chosen.len()
        );
        return Ok(());
    }
    let mut accepted = 0;
    let event_id = cx.event_id;
    for view in chosen {
        let command = Command::verify(view.version);
        cx.backend
            .apply(&Actor::Human, &view.id, &command, event_id)?;
        accepted += 1;
    }
    println!("accepted {accepted} card(s)");
    Ok(())
}
