//! Review: an annotation on a `done` card, and the rejection edge next to it.
//!
//! A review is deliberately not a fifth state. It records that a second agent
//! read the finished work at a particular version; a later transition makes
//! that reading stale, while the annotation itself leaves the state and version
//! alone so it cannot invalidate itself.

use crate::state::card::{Card, CardState, LeaseSecs, Timestamp};
use crate::state::id::AgentId;
use crate::state::machine::{CardEvent, EventKind, Transition, TransitionError};

/// The lease a rejected card gets when it returns to `in_progress`.
///
/// A card in progress must have a lease; rejecting hands the work back to the
/// agent that did it rather than leaving it in a state no one can renew.
const REJECT_LEASE: LeaseSecs = 1_800;

/// Whether a review may be recorded at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewDecision {
    /// The reviewer is independent and read the current version.
    Allow,
    /// The card moved after the reviewer read it.
    Stale {
        /// Version the reviewer read.
        reviewed: u64,
        /// Version the card has now.
        current: u64,
    },
    /// The reviewer wrote the work it is approving.
    SameAgent,
}

/// The independence and version rule, as one pure decision.
pub fn decide(
    owner: Option<&AgentId>,
    reviewer: &AgentId,
    version_at_review: u64,
    current_version: u64,
) -> ReviewDecision {
    if version_at_review != current_version {
        return ReviewDecision::Stale {
            reviewed: version_at_review,
            current: current_version,
        };
    }
    if owner == Some(reviewer) {
        return ReviewDecision::SameAgent;
    }
    ReviewDecision::Allow
}

/// Record an approval annotation on a `done` card.
///
/// The card's state, version and `updated_at` do not move: the review is bound
/// to the version it read, and only a transition can move that version.
pub fn approve(
    card: &Card,
    reviewer: &AgentId,
    expected_version: u64,
    evidence: &str,
    now: Timestamp,
) -> Result<(Card, CardEvent), TransitionError> {
    card.check_invariants()
        .map_err(TransitionError::InvalidCard)?;
    if card.state != CardState::Done {
        return Err(TransitionError::Illegal {
            from: card.state,
            command: "review",
        });
    }
    check_decide(card, reviewer, expected_version)?;
    let evidence = evidence.trim();
    if evidence.is_empty() {
        return Err(TransitionError::EmptyEvidence);
    }

    let mut next = card.clone();
    next.reviewed_by = Some(reviewer.clone());
    next.reviewed_at = Some(now);
    next.reviewed_version = Some(card.version);
    next.evidence = Some(evidence.to_owned());
    next.check_invariants()
        .map_err(TransitionError::InvalidCard)?;

    let event = CardEvent {
        seq: None,
        card: card.id.clone(),
        kind: EventKind::Reviewed,
        actor: format!("agent:{reviewer}"),
        at: now,
        from: CardState::Done,
        to: CardState::Done,
        reason: Some(evidence.to_owned()),
        version: card.version,
    };
    Ok((next, event))
}

/// Reject finished work: a real transition back to `in_progress`.
///
/// The rejection reuses the `reopened` event kind and carries the reviewer's
/// reason there; the card returns to its author, with a fresh lease, so the
/// fixing agent can pick the work up without a claim race.
pub fn reject(
    card: &Card,
    reviewer: &AgentId,
    expected_version: u64,
    reason: &str,
    now: Timestamp,
) -> Result<Transition, TransitionError> {
    card.check_invariants()
        .map_err(TransitionError::InvalidCard)?;
    let from = card.state;
    if from != CardState::Done {
        return Err(TransitionError::Illegal {
            from,
            command: "review",
        });
    }
    check_decide(card, reviewer, expected_version)?;
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(TransitionError::EmptyReason { command: "review" });
    }

    let mut next = card.clone();
    next.state = CardState::InProgress;
    // A card finished by hand has no owner; give the returned work to the
    // reviewer so the invariant that in_progress has an owner still holds.
    next.owner = card.owner.clone().or_else(|| Some(reviewer.clone()));
    next.lease_expires_at = Some(now.saturating_add(REJECT_LEASE));
    next.blocked_on = None;
    next.blocked_reason = None;
    next.depends_on = None;
    next.verified_at = None;
    next.reopens += 1;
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
        kind: EventKind::Reopened,
        actor: format!("agent:{reviewer}"),
        at: now,
        from,
        to: next.state,
        reason: Some(reason.to_owned()),
        version: next.version,
    };
    Ok(Transition { card: next, event })
}

fn check_decide(
    card: &Card,
    reviewer: &AgentId,
    expected_version: u64,
) -> Result<(), TransitionError> {
    match decide(
        card.owner.as_ref(),
        reviewer,
        expected_version,
        card.version,
    ) {
        ReviewDecision::Allow => Ok(()),
        ReviewDecision::SameAgent => Err(TransitionError::ReviewByOwner {
            card: card.id.clone(),
            owner: card.owner.clone().unwrap_or_else(|| reviewer.clone()),
            reviewer: reviewer.clone(),
        }),
        ReviewDecision::Stale { reviewed, current } => {
            Err(TransitionError::StaleReview { reviewed, current })
        }
    }
}
