//! One function per verb: the body the transition table dispatches to.

use crate::state::actor::Actor;
use crate::state::card::{BlockedOn, Card, CardState, LeaseSecs, Timestamp};
use crate::state::command::Command;
use crate::state::event::{EventKind, TransitionError};
use crate::state::id::CardId;

/// `idle -> in_progress`. Agents only; the human never holds cards.
pub(super) fn claim(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    lease: LeaseSecs,
    now: Timestamp,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    let Some(agent) = actor.agent() else {
        return Err(match actor {
            Actor::System => TransitionError::SystemCannotAct,
            _ => TransitionError::HumanCannotClaim,
        });
    };
    require(from == CardState::Idle, from, command)?;
    if lease <= 0 {
        return Err(TransitionError::InvalidLease(lease));
    }
    next.state = CardState::InProgress;
    next.owner = Some(agent.clone());
    next.lease_expires_at = Some(now.saturating_add(lease));
    next.attempts += 1;
    Ok((EventKind::Claimed, None))
}

/// `in_progress -> in_progress`. The owner pushes its own lease out.
pub(super) fn renew(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    lease: LeaseSecs,
    now: Timestamp,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require(from == CardState::InProgress, from, command)?;
    require_owner(card, actor, command)?;
    if lease <= 0 {
        return Err(TransitionError::InvalidLease(lease));
    }
    // Recovery, not progress: the card is still held, so neither the
    // state nor `attempts` moves. Bumping the version keeps every write
    // on the same optimistic path.
    next.lease_expires_at = Some(now.saturating_add(lease));
    Ok((EventKind::Renewed, None))
}

/// `in_progress -> idle`. Hands the card back to the pool.
pub(super) fn release(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    reason: Option<&str>,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require(from == CardState::InProgress, from, command)?;
    require_owner(card, actor, command)?;
    next.state = CardState::Idle;
    next.owner = None;
    next.lease_expires_at = None;
    Ok((EventKind::Released, reason.map(str::to_owned)))
}

/// `idle|in_progress -> blocked`.
pub(super) fn block(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    on: BlockedOn,
    reason: &str,
    depends_on: Option<&CardId>,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require(
        matches!(from, CardState::Idle | CardState::InProgress),
        from,
        command,
    )?;
    if from == CardState::InProgress {
        require_owner(card, actor, command)?;
    }
    let reason = require_reason(command, reason)?;
    if (on == BlockedOn::Dependency) != depends_on.is_some() {
        return Err(TransitionError::DependencyMismatch { on });
    }
    next.state = CardState::Blocked;
    next.blocked_on = Some(on);
    next.blocked_reason = Some(reason.clone());
    next.depends_on = depends_on.cloned();
    next.lease_expires_at = None;
    Ok((EventKind::Blocked, Some(reason)))
}

/// `blocked -> idle`.
pub(super) fn unblock(
    card: &Card,
    command: &Command,
    next: &mut Card,
) -> Result<(EventKind, Option<String>), TransitionError> {
    require(card.state == CardState::Blocked, card.state, command)?;
    next.state = CardState::Idle;
    next.owner = None;
    next.blocked_on = None;
    next.blocked_reason = None;
    next.depends_on = None;
    Ok((EventKind::Unblocked, None))
}

/// `in_progress|blocked -> done`.
pub(super) fn done(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    reason: Option<&str>,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require(
        matches!(from, CardState::InProgress | CardState::Blocked),
        from,
        command,
    )?;
    if from == CardState::InProgress {
        require_owner(card, actor, command)?;
    }
    next.state = CardState::Done;
    next.lease_expires_at = None;
    next.blocked_on = None;
    next.blocked_reason = None;
    next.depends_on = None;
    next.verified_at = None;
    Ok((EventKind::Completed, reason.map(str::to_owned)))
}

/// `done -> idle`. The "revisited" path; increments `reopens`.
pub(super) fn reopen(
    card: &Card,
    command: &Command,
    next: &mut Card,
    reason: &str,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require(from == CardState::Done, from, command)?;
    let reason = require_reason(command, reason)?;
    next.state = CardState::Idle;
    next.owner = None;
    next.verified_at = None;
    next.reopens += 1;
    Ok((EventKind::Reopened, Some(reason)))
}

/// `idle|in_progress -> done`. The human did the work and accepted it.
pub(super) fn human_done(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    reason: &str,
    now: Timestamp,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require_human(actor, command)?;
    require(
        matches!(from, CardState::Idle | CardState::InProgress),
        from,
        command,
    )?;
    let reason = require_reason(command, reason)?;
    // The human who did the work is also the referee who accepts it, so
    // one command records both facts. `human_completed` keeps it distinct
    // from an agent's `completed` followed by a human's `verified`.
    //
    // The owner is cleared: no agent finished this, and leaving the last
    // holder on the card would credit them with work they did not do.
    next.state = CardState::Done;
    next.owner = None;
    next.lease_expires_at = None;
    next.blocked_on = None;
    next.blocked_reason = None;
    next.depends_on = None;
    next.verified_at = Some(now);
    Ok((EventKind::HumanCompleted, Some(reason)))
}

/// `done -> done`, setting `verified_at`. Humans only.
pub(super) fn verify(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    now: Timestamp,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require_human(actor, command)?;
    require(from == CardState::Done, from, command)?;
    if next.verified_at.is_some() {
        return Err(TransitionError::AlreadyVerified);
    }
    next.verified_at = Some(now);
    Ok((EventKind::Verified, None))
}

/// Any live state `-> idle`, ignoring ownership and leases. Humans only.
pub(super) fn force_release(
    card: &Card,
    actor: &Actor,
    command: &Command,
    next: &mut Card,
    reason: &str,
) -> Result<(EventKind, Option<String>), TransitionError> {
    let from = card.state;
    require_human(actor, command)?;
    require(
        matches!(from, CardState::InProgress | CardState::Blocked),
        from,
        command,
    )?;
    let reason = require_reason(command, reason)?;
    next.state = CardState::Idle;
    next.owner = None;
    next.lease_expires_at = None;
    next.blocked_on = None;
    next.blocked_reason = None;
    next.depends_on = None;
    Ok((EventKind::ForceReleased, Some(reason)))
}

fn require(condition: bool, from: CardState, command: &Command) -> Result<(), TransitionError> {
    if condition {
        Ok(())
    } else {
        Err(TransitionError::Illegal {
            from,
            command: command.name(),
        })
    }
}

fn require_owner(card: &Card, actor: &Actor, command: &Command) -> Result<(), TransitionError> {
    if actor.is_human() {
        return Ok(());
    }
    match (actor.agent(), card.owner.as_ref()) {
        (Some(agent), Some(owner)) if agent == owner => Ok(()),
        _ => Err(TransitionError::NotOwner {
            card: card.id.clone(),
            command: command.name(),
            owner: card.owner.clone(),
            actor: actor.clone(),
        }),
    }
}

fn require_human(actor: &Actor, command: &Command) -> Result<(), TransitionError> {
    if actor.is_human() {
        Ok(())
    } else {
        Err(TransitionError::HumanOnly {
            command: command.name(),
        })
    }
}

fn require_reason(command: &Command, reason: &str) -> Result<String, TransitionError> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err(TransitionError::EmptyReason {
            command: command.name(),
        });
    }
    Ok(trimmed.to_owned())
}
