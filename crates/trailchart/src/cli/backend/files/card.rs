//! A card file, the domain card, and the wire view: three shapes, one card.
//!
//! A file says what the work is and who holds it. It has no version, no lease
//! and no event log, so those are synthesized for the pure transition and then
//! dropped again: what goes back on disk is only what a file can honestly say.
//! The machine still decides legality, so file mode cannot accept an edge the
//! board forbids.

use crate::protocol::{CardDoc, CardView, format_stamp, parse_stamp};
use crate::state::{AgentId, BlockedOn, Card, CardId, CardState};

use crate::cli::error::CliError;

/// The project a card id names: everything before the last dash.
pub fn project_of(id: &str) -> Option<&str> {
    id.rsplit_once('-')
        .map(|(slug, _)| slug)
        .filter(|slug| !slug.is_empty())
}

/// The lease a file-mode card carries while it is being transitioned.
///
/// A file has no leases: nothing expires on its own, and a stale claim is a
/// visible `claimed_at`. The machine requires a lease for `in_progress`, so it
/// gets one that is never written and never read back.
const SYNTHETIC_LEASE: i64 = 3_600;

/// Read a file as the domain card the machine needs.
pub fn to_card(doc: &CardDoc, now: i64) -> Result<Card, CliError> {
    let meta = &doc.meta;
    let reject = |why: String| CliError::Rejected(format!("card '{}': {why}", meta.id));
    let id = CardId::parse(meta.id.clone()).map_err(|e| reject(e.to_string()))?;
    let owner = meta
        .owner
        .as_ref()
        .map(|name| AgentId::parse(name.clone()))
        .transpose()
        .map_err(|e| reject(e.to_string()))?;
    let blocked_on = meta
        .blocked_on
        .as_deref()
        .map(|raw| {
            BlockedOn::parse(raw).ok_or_else(|| reject(format!("unknown blocked_on '{raw}'")))
        })
        .transpose()?;
    // A file may name several cards as intent; the machine names one, and only
    // while a dependency block is what stops the work. The first is the same
    // choice `push` makes, so the two paths agree about what it means.
    let depends_on = match (meta.state, blocked_on) {
        (CardState::Blocked, Some(BlockedOn::Dependency)) => meta
            .depends_on
            .first()
            .map(|dep| CardId::parse(dep.clone()))
            .transpose()
            .map_err(|e| reject(e.to_string()))?,
        _ => None,
    };
    let created_at = stamp(&meta.created, &meta.id)?;
    let claimed_at = meta
        .claimed_at
        .as_deref()
        .map(|raw| stamp(raw, &meta.id))
        .transpose()?;
    let verified_at = meta
        .verified_at
        .as_deref()
        .map(|raw| stamp(raw, &meta.id))
        .transpose()?;
    let reviewed_by = meta
        .reviewed_by
        .as_ref()
        .map(|name| AgentId::parse(name.clone()))
        .transpose()
        .map_err(|e| reject(e.to_string()))?;
    let reviewed_at = meta
        .reviewed_at
        .as_deref()
        .map(|raw| stamp(raw, &meta.id))
        .transpose()?;
    let lease_expires_at =
        (meta.state == CardState::InProgress).then_some(now.saturating_add(SYNTHETIC_LEASE));
    let card = Card {
        id,
        state: meta.state,
        owner,
        lease_expires_at,
        blocked_on,
        blocked_reason: meta.blocked_reason.clone(),
        depends_on,
        attempts: meta.attempts,
        // A file keeps no rejection counter; `reopen` is in the git history.
        reopens: 0,
        // A file has no version. One is the machine's starting point, and the
        // caller's `--version` is refused before it ever gets here.
        version: 1,
        verified_at,
        reviewed_by,
        reviewed_at,
        reviewed_version: meta.reviewed_version,
        evidence: meta.evidence.clone(),
        created_at,
        // The claim instant is the most recent thing a card file records.
        updated_at: claimed_at.unwrap_or(created_at).max(created_at),
    };
    card.check_invariants().map_err(|invariant| {
        reject(format!(
            "it is in an impossible shape: {invariant}; run `tt check` in the repository"
        ))
    })?;
    Ok(card)
}

/// Present a card the way the rest of the CLI expects it.
pub fn to_view(doc: &CardDoc, card: &Card, project: &str) -> CardView {
    let body = doc.body.trim();
    let mut view = CardView::new(
        card,
        project.to_owned(),
        doc.meta.title.clone(),
        (!body.is_empty()).then(|| doc.body.clone()),
    );
    // A file has no version and no lease: printing v7 or a lease expiry would
    // describe a board that is not there.
    view.version = 1;
    view.lease_expires_at = None;
    view.reopens = 0;
    view.updated_at = card.updated_at;
    view
}

/// Write an accepted transition back into the file, and nothing else.
///
/// Title, body and the card's identity are the file's own; the machine does not
/// own them, so they are left exactly as they were.
pub fn absorb(doc: &mut CardDoc, next: &Card, now: i64) {
    let was_blocked = doc.meta.state == CardState::Blocked;
    doc.meta.state = next.state;
    doc.meta.owner = next.owner.as_ref().map(ToString::to_string);
    doc.meta.attempts = next.attempts;
    doc.meta.blocked_on = next.blocked_on.map(|on| on.as_str().to_owned());
    doc.meta.blocked_reason = next.blocked_reason.clone();
    doc.meta.depends_on = if next.blocked_on == Some(BlockedOn::Dependency) {
        next.depends_on.iter().map(ToString::to_string).collect()
    } else if was_blocked {
        // The block ended, so the dependency it named was consumed. Leaving it
        // would describe a wait that is over.
        Vec::new()
    } else {
        // Intent dependencies on an idle or running card belong to the file:
        // the machine does not model them until a block names one.
        doc.meta.depends_on.clone()
    };
    doc.meta.verified_at = next.verified_at.map(format_stamp);
    doc.meta.reviewed_by = next.reviewed_by.as_ref().map(ToString::to_string);
    doc.meta.reviewed_at = next.reviewed_at.map(format_stamp);
    doc.meta.reviewed_version = next.reviewed_version;
    doc.meta.evidence = next.evidence.clone();
    doc.meta.claimed_at = match next.state {
        // `renew` must not move the instant the claim began.
        CardState::InProgress => Some(
            doc.meta
                .claimed_at
                .clone()
                .unwrap_or_else(|| format_stamp(now)),
        ),
        _ => None,
    };
}

fn stamp(text: &str, id: &str) -> Result<i64, CliError> {
    parse_stamp(text).ok_or_else(|| {
        CliError::Rejected(format!(
            "card '{id}': '{text}' is not a YYYY-MM-DDTHH:MM:SSZ timestamp"
        ))
    })
}
