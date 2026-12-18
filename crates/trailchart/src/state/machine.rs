//! The transition function: one command, one actor, one new card.

use crate::state::actor::Actor;
use crate::state::card::{Card, CardState, Timestamp};
use crate::state::command::Command;
use crate::state::event::{CardEvent, EventKind, Transition, TransitionError};
use crate::state::verbs;

/// Apply one command.
///
/// Pure: the same card, actor, command and `now` always produce the same
/// result. The returned card satisfies every invariant, or you get an error.
pub fn apply(
    card: &Card,
    actor: &Actor,
    command: &Command,
    now: Timestamp,
) -> Result<Transition, TransitionError> {
    card.check_invariants()
        .map_err(TransitionError::InvalidCard)?;

    let expected = command.expected_version();
    if expected != card.version {
        return Err(TransitionError::VersionConflict {
            expected,
            actual: card.version,
        });
    }

    let from = card.state;
    let mut next = card.clone();
    let (kind, reason) = match command {
        Command::Claim { lease, .. } => verbs::claim(card, actor, command, &mut next, *lease, now)?,
        Command::Renew { lease, .. } => verbs::renew(card, actor, command, &mut next, *lease, now)?,
        Command::Release { reason, .. } => {
            verbs::release(card, actor, command, &mut next, reason.as_deref())?
        }
        Command::Block {
            on,
            reason,
            depends_on,
            ..
        } => verbs::block(
            card,
            actor,
            command,
            &mut next,
            *on,
            reason,
            depends_on.as_ref(),
        )?,
        Command::Unblock { .. } => verbs::unblock(card, command, &mut next)?,
        Command::Done { reason, .. } => {
            verbs::done(card, actor, command, &mut next, reason.as_deref())?
        }
        Command::Reopen { reason, .. } => verbs::reopen(card, command, &mut next, reason)?,
        Command::HumanDone { reason, .. } => {
            verbs::human_done(card, actor, command, &mut next, reason, now)?
        }
        Command::Verify { .. } => verbs::verify(card, actor, command, &mut next, now)?,
        Command::ForceRelease { reason, .. } => {
            verbs::force_release(card, actor, command, &mut next, reason)?
        }
    };

    // A review is bound to the version it read, so a transition ends its currency - but
    // only the acceptance may keep its provenance. A reopen means the work moved and
    // nobody knows who read it; a verify means somebody acted on the review, and erasing
    // it there leaves an accepted card reading as reviewed by nobody.
    if !matches!(command, Command::Verify { .. }) {
        next.reviewed_by = None;
        next.reviewed_at = None;
        next.reviewed_version = None;
        next.evidence = None;
    }
    next.version = card.version + 1;
    next.updated_at = now.max(card.updated_at);
    next.check_invariants()
        .map_err(TransitionError::InvalidCard)?;

    let event = CardEvent {
        seq: None,
        card: next.id.clone(),
        kind,
        actor: actor.label(),
        at: now,
        from,
        to: next.state,
        reason,
        version: next.version,
    };
    Ok(Transition { card: next, event })
}

/// Reclaim cards whose owner stopped renewing its lease.
///
/// This is the implicit transition: no command, no actor, just the clock. It
/// returns `None` when nothing has lapsed, so callers can run it on every read.
pub fn settle(card: &Card, now: Timestamp) -> Result<Option<Transition>, TransitionError> {
    card.check_invariants()
        .map_err(TransitionError::InvalidCard)?;
    if !card.is_off_trail(now) {
        return Ok(None);
    }

    let from = card.state;
    let mut next = card.clone();
    next.state = CardState::Idle;
    next.owner = None;
    next.lease_expires_at = None;
    next.reviewed_by = None;
    next.reviewed_at = None;
    next.reviewed_version = None;
    next.evidence = None;
    next.version = card.version + 1;
    next.updated_at = now.max(card.updated_at);
    next.check_invariants()
        .map_err(TransitionError::InvalidCard)?;

    let event = CardEvent {
        seq: None,
        card: next.id.clone(),
        kind: EventKind::LeaseExpired,
        actor: Actor::System.label(),
        at: now,
        from,
        to: next.state,
        reason: None,
        version: next.version,
    };
    Ok(Some(Transition { card: next, event }))
}
