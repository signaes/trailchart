//! The transition function: one command, one actor, one new card.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::state::card::{BlockedOn, Card, CardState, Invariant, LeaseSecs, Timestamp};
use crate::state::id::{AgentId, CardId};

/// Who is acting on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// The human owner of the board: referee, not worker.
    Human,
    /// An agent, identified by the name it claims under.
    Agent(AgentId),
    /// The clock. Only [`settle`] produces it.
    System,
}

impl Actor {
    /// Stable label used in the event log: `human`, `system`, `agent:<id>`.
    pub fn label(&self) -> String {
        match self {
            Self::Human => "human".to_owned(),
            Self::System => "system".to_owned(),
            Self::Agent(id) => format!("agent:{id}"),
        }
    }

    /// The agent behind this actor, if any.
    pub fn agent(&self) -> Option<&AgentId> {
        match self {
            Self::Agent(id) => Some(id),
            _ => None,
        }
    }

    /// True for [`Actor::Human`].
    pub fn is_human(&self) -> bool {
        matches!(self, Self::Human)
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// A request to move a card. Every command carries the version the caller read,
/// so a stale agent is rejected instead of overwriting newer work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `idle -> in_progress`. Agents only; the human never holds cards.
    Claim {
        /// How long the claim stays valid without a renewal.
        lease: LeaseSecs,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `in_progress -> in_progress`. The owner pushes its own lease out; the
    /// state, the owner and the attempt counter do not change.
    Renew {
        /// New lease length, measured from `now`.
        lease: LeaseSecs,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `in_progress -> idle`. Hands the card back to the pool.
    Release {
        /// Why, for the event log.
        reason: Option<String>,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `idle|in_progress -> blocked`.
    Block {
        /// Who or what must move.
        on: BlockedOn,
        /// Mandatory explanation.
        reason: String,
        /// Required exactly when `on` is [`BlockedOn::Dependency`].
        depends_on: Option<CardId>,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `blocked -> idle`. Returns the card to the pool; claim it to resume.
    Unblock {
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `in_progress|blocked -> done`.
    Done {
        /// What was done, for the event log.
        reason: Option<String>,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `done -> idle`. The "revisited" path; increments `reopens`.
    Reopen {
        /// What was insufficient.
        reason: String,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `idle|in_progress -> done`. The human did the work themselves, so
    /// completion and acceptance are the same act. Humans only.
    HumanDone {
        /// What was done. Mandatory: it is the only record of the work.
        reason: String,
        /// Version the caller observed.
        expected_version: u64,
    },
    /// `done -> done`, setting `verified_at`. Humans only.
    Verify {
        /// Version the caller observed.
        expected_version: u64,
    },
    /// Any live state `-> idle`, ignoring ownership and leases. Humans only.
    ForceRelease {
        /// Mandatory explanation.
        reason: String,
        /// Version the caller observed.
        expected_version: u64,
    },
}

impl Command {
    /// Command names, in CLI order.
    pub const ALL_NAMES: [&'static str; 10] = [
        "claim",
        "renew",
        "release",
        "block",
        "unblock",
        "done",
        "reopen",
        "human-done",
        "verify",
        "force-release",
    ];

    /// The command's CLI name, used in error messages.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Claim { .. } => "claim",
            Self::Renew { .. } => "renew",
            Self::Release { .. } => "release",
            Self::Block { .. } => "block",
            Self::Unblock { .. } => "unblock",
            Self::Done { .. } => "done",
            Self::HumanDone { .. } => "human-done",
            Self::Reopen { .. } => "reopen",
            Self::Verify { .. } => "verify",
            Self::ForceRelease { .. } => "force-release",
        }
    }

    /// The version the caller believed it was acting on.
    pub fn expected_version(&self) -> u64 {
        match self {
            Self::Claim {
                expected_version, ..
            }
            | Self::Renew {
                expected_version, ..
            }
            | Self::Release {
                expected_version, ..
            }
            | Self::Block {
                expected_version, ..
            }
            | Self::Unblock { expected_version }
            | Self::Done {
                expected_version, ..
            }
            | Self::HumanDone {
                expected_version, ..
            }
            | Self::Reopen {
                expected_version, ..
            }
            | Self::Verify { expected_version }
            | Self::ForceRelease {
                expected_version, ..
            } => *expected_version,
        }
    }

    /// `claim` with a lease.
    pub fn claim(lease: LeaseSecs, expected_version: u64) -> Self {
        Self::Claim {
            lease,
            expected_version,
        }
    }

    /// `renew` with a new lease length.
    pub fn renew(lease: LeaseSecs, expected_version: u64) -> Self {
        Self::Renew {
            lease,
            expected_version,
        }
    }

    /// `release` with an optional reason.
    pub fn release(reason: Option<&str>, expected_version: u64) -> Self {
        Self::Release {
            reason: reason.map(str::to_owned),
            expected_version,
        }
    }

    /// `block` with a reason and an optional dependency.
    pub fn block(
        on: BlockedOn,
        reason: &str,
        depends_on: Option<CardId>,
        expected_version: u64,
    ) -> Self {
        Self::Block {
            on,
            reason: reason.to_owned(),
            depends_on,
            expected_version,
        }
    }

    /// `unblock`.
    pub fn unblock(expected_version: u64) -> Self {
        Self::Unblock { expected_version }
    }

    /// `done` with an optional note.
    pub fn done(reason: Option<&str>, expected_version: u64) -> Self {
        Self::Done {
            reason: reason.map(str::to_owned),
            expected_version,
        }
    }

    /// `human-done` with a mandatory note.
    pub fn human_done(reason: &str, expected_version: u64) -> Self {
        Self::HumanDone {
            reason: reason.to_owned(),
            expected_version,
        }
    }

    /// `reopen` with a mandatory reason.
    pub fn reopen(reason: &str, expected_version: u64) -> Self {
        Self::Reopen {
            reason: reason.to_owned(),
            expected_version,
        }
    }

    /// `verify`.
    pub fn verify(expected_version: u64) -> Self {
        Self::Verify { expected_version }
    }

    /// `force-release` with a mandatory reason.
    pub fn force_release(reason: &str, expected_version: u64) -> Self {
        Self::ForceRelease {
            reason: reason.to_owned(),
            expected_version,
        }
    }
}

/// What happened, in a form that can be appended to an audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The card on disk breaks an invariant; see [`Invariant`].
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
        Command::Claim { lease, .. } => {
            let Some(agent) = actor.agent() else {
                return Err(match actor {
                    Actor::System => TransitionError::SystemCannotAct,
                    _ => TransitionError::HumanCannotClaim,
                });
            };
            require(from == CardState::Idle, from, command)?;
            if *lease <= 0 {
                return Err(TransitionError::InvalidLease(*lease));
            }
            next.state = CardState::InProgress;
            next.owner = Some(agent.clone());
            next.lease_expires_at = Some(now.saturating_add(*lease));
            next.attempts += 1;
            (EventKind::Claimed, None)
        }
        Command::Renew { lease, .. } => {
            require(from == CardState::InProgress, from, command)?;
            require_owner(card, actor, command)?;
            if *lease <= 0 {
                return Err(TransitionError::InvalidLease(*lease));
            }
            // Recovery, not progress: the card is still held, so neither the
            // state nor `attempts` moves. Bumping the version keeps every write
            // on the same optimistic path.
            next.lease_expires_at = Some(now.saturating_add(*lease));
            (EventKind::Renewed, None)
        }
        Command::Release { reason, .. } => {
            require(from == CardState::InProgress, from, command)?;
            require_owner(card, actor, command)?;
            next.state = CardState::Idle;
            next.owner = None;
            next.lease_expires_at = None;
            (EventKind::Released, reason.clone())
        }
        Command::Block {
            on,
            reason,
            depends_on,
            ..
        } => {
            require(
                matches!(from, CardState::Idle | CardState::InProgress),
                from,
                command,
            )?;
            if from == CardState::InProgress {
                require_owner(card, actor, command)?;
            }
            let reason = require_reason(command, reason)?;
            if (*on == BlockedOn::Dependency) != depends_on.is_some() {
                return Err(TransitionError::DependencyMismatch { on: *on });
            }
            next.state = CardState::Blocked;
            next.blocked_on = Some(*on);
            next.blocked_reason = Some(reason.clone());
            next.depends_on = depends_on.clone();
            next.lease_expires_at = None;
            (EventKind::Blocked, Some(reason))
        }
        Command::Unblock { .. } => {
            require(from == CardState::Blocked, from, command)?;
            next.state = CardState::Idle;
            next.owner = None;
            next.blocked_on = None;
            next.blocked_reason = None;
            next.depends_on = None;
            (EventKind::Unblocked, None)
        }
        Command::Done { reason, .. } => {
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
            (EventKind::Completed, reason.clone())
        }
        Command::Reopen { reason, .. } => {
            require(from == CardState::Done, from, command)?;
            let reason = require_reason(command, reason)?;
            next.state = CardState::Idle;
            next.owner = None;
            next.verified_at = None;
            next.reopens += 1;
            (EventKind::Reopened, Some(reason))
        }
        Command::HumanDone { reason, .. } => {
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
            (EventKind::HumanCompleted, Some(reason))
        }
        Command::Verify { .. } => {
            require_human(actor, command)?;
            require(from == CardState::Done, from, command)?;
            if next.verified_at.is_some() {
                return Err(TransitionError::AlreadyVerified);
            }
            next.verified_at = Some(now);
            (EventKind::Verified, None)
        }
        Command::ForceRelease { reason, .. } => {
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
            (EventKind::ForceReleased, Some(reason))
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
