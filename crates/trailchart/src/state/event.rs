//! What happened, and what can stop it from happening.

use std::fmt;

use crate::state::actor::Actor;
use crate::state::card::{BlockedOn, Card, CardState, Invariant, LeaseSecs, Timestamp};
use crate::state::id::{AgentId, CardId};

/// What happened, in a form that can be appended to an audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// The card came into being. The board keeps `created_at` on the card but
    /// records no row for the act, so this one is synthesized at read time: the
    /// log should start at the beginning, not at the first transition.
    Created,
    /// An agent took the card.
    Claimed,
    /// The owner pushed its lease out.
    Renewed,
    /// The owner handed the card back.
    Released,
    /// Work stopped on purpose.
    Blocked,
    /// The blocker cleared.
    Unblocked,
    /// The work finished.
    Completed,
    /// Another agent reviewed the finished work. An annotation, not a move.
    Reviewed,
    /// Finished work was rejected.
    Reopened,
    /// A human did the work and accepted it in the same act.
    HumanCompleted,
    /// A human accepted finished work.
    Verified,
    /// The owner's lease lapsed; the card went back to the pool.
    LeaseExpired,
    /// A human overrode a live claim.
    ForceReleased,
}

impl EventKind {
    /// Every event kind, in lifecycle order.
    pub const ALL: [Self; 13] = [
        Self::Created,
        Self::Claimed,
        Self::Renewed,
        Self::Released,
        Self::Blocked,
        Self::Unblocked,
        Self::Completed,
        Self::Reviewed,
        Self::Reopened,
        Self::HumanCompleted,
        Self::Verified,
        Self::LeaseExpired,
        Self::ForceReleased,
    ];

    /// Parse a wire value.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == raw)
    }

    /// The stable value used on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Claimed => "claimed",
            Self::Renewed => "renewed",
            Self::Released => "released",
            Self::Blocked => "blocked",
            Self::Unblocked => "unblocked",
            Self::Completed => "completed",
            Self::Reviewed => "reviewed",
            Self::Reopened => "reopened",
            Self::HumanCompleted => "human_completed",
            Self::Verified => "verified",
            Self::LeaseExpired => "lease_expired",
            Self::ForceReleased => "force_released",
        }
    }
}

impl fmt::Display for EventKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One accepted transition, ready to be persisted next to the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardEvent {
    /// The record's own identifier: the database sequence number, assigned by the
    /// store on the way in. `None` for an event the domain produces (it is not
    /// stored yet) and for the synthesized `created` row, which is not a record.
    pub seq: Option<u64>,
    /// Which card moved.
    pub card: CardId,
    /// What happened.
    pub kind: EventKind,
    /// `human`, `system` or `agent:<id>`.
    pub actor: String,
    /// When it happened.
    pub at: Timestamp,
    /// State before.
    pub from: CardState,
    /// State after.
    pub to: CardState,
    /// Why, when the command carried one.
    pub reason: Option<String>,
    /// Card version after the transition.
    pub version: u64,
}

/// A new card plus the event that produced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    /// The card after the transition.
    pub card: Card,
    /// The audit entry.
    pub event: CardEvent,
}

/// Everything that can stop a command from being applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransitionError {
    /// The card on disk breaks an invariant; see [`Invariant`](crate::state::Invariant).
    InvalidCard(Invariant),
    /// Someone else moved the card since the caller read it.
    VersionConflict {
        /// Version the caller sent.
        expected: u64,
        /// Version the card actually has.
        actual: u64,
    },
    /// The command is not legal in the card's current state.
    Illegal {
        /// State the card is in.
        from: CardState,
        /// Command that was refused.
        command: &'static str,
    },
    /// An agent tried to act on a card another agent holds.
    NotOwner {
        /// Card in question.
        card: CardId,
        /// Command that was refused.
        command: &'static str,
        /// Current owner.
        owner: Option<AgentId>,
        /// Who tried.
        actor: Actor,
    },
    /// Only humans may run this command.
    HumanOnly {
        /// Command that was refused.
        command: &'static str,
    },
    /// The human does not hold cards; agents do.
    HumanCannotClaim,
    /// A system transition cannot be requested directly.
    SystemCannotAct,
    /// The command requires a non-empty reason.
    EmptyReason {
        /// Command that was refused.
        command: &'static str,
    },
    /// `depends_on` must be set exactly when blocking on a dependency.
    DependencyMismatch {
        /// The blocking reason that was sent.
        on: BlockedOn,
    },
    /// A lease must be a positive number of seconds.
    InvalidLease(LeaseSecs),
    /// A review tried to approve its own author's card.
    ReviewByOwner {
        /// Card in question.
        card: CardId,
        /// Agent that owns the finished work.
        owner: AgentId,
        /// Agent that tried to review it.
        reviewer: AgentId,
    },
    /// A review was based on a version the card has already left behind.
    StaleReview {
        /// Version the reviewer read.
        reviewed: u64,
        /// Version the card actually has.
        current: u64,
    },
    /// A review was submitted without evidence.
    EmptyEvidence,
    /// The card was already accepted.
    AlreadyVerified,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCard(invariant) => {
                write!(f, "card is in an impossible shape: {invariant}")
            }
            Self::VersionConflict { expected, actual } => write!(
                f,
                "card moved since you read it (you had version {expected}, it is {actual}); re-read and retry"
            ),
            Self::Illegal { from, command } => {
                write!(f, "cannot '{command}' a card in state '{from}'")
            }
            Self::NotOwner {
                card,
                command,
                owner,
                actor,
            } => match owner {
                Some(owner) => write!(
                    f,
                    "{actor} cannot '{command}' card '{card}': held by agent:{owner}"
                ),
                None => write!(f, "{actor} cannot '{command}' card '{card}': it is unowned"),
            },
            Self::HumanOnly { command } => {
                write!(f, "'{command}' is human-only; agents cannot run it")
            }
            Self::HumanCannotClaim => {
                f.write_str("humans do not claim cards; assign the work to an agent")
            }
            Self::SystemCannotAct => {
                f.write_str("system transitions are produced by the clock, not requested")
            }
            Self::EmptyReason { command } => {
                write!(f, "'{command}' requires a non-empty --reason")
            }
            Self::DependencyMismatch { on } => write!(
                f,
                "'block --on dependency' requires --depends-on, and no other reason accepts it (sent '{on}')"
            ),
            Self::InvalidLease(lease) => {
                write!(f, "lease must be a positive number of seconds, got {lease}")
            }
            Self::ReviewByOwner {
                card,
                owner,
                reviewer,
            } => write!(
                f,
                "agent '{reviewer}' cannot review card '{card}': it is owned by agent '{owner}'; a review needs a second agent"
            ),
            Self::StaleReview { reviewed, current } => write!(
                f,
                "review is stale: it read version {reviewed}, the card is at version {current}; re-read and review the current version"
            ),
            Self::EmptyEvidence => {
                f.write_str("'review' requires a non-empty --evidence (what was run, what was read, what was not checked)")
            }
            Self::AlreadyVerified => f.write_str("card was already verified"),
        }
    }
}

impl std::error::Error for TransitionError {}
