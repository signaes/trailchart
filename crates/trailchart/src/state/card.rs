//! Card data, and the invariants that keep the four states meaningful.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::state::id::{AgentId, CardId};

/// Unix timestamp in seconds (UTC).
pub type Timestamp = i64;

/// Lease length in seconds.
pub type LeaseSecs = i64;

/// The four states a card can be in.
///
/// Anything else you might want (`created`, `paused`, `restarted`, `revisited`)
/// is a field or a counter, not a state — see the crate docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardState {
    /// Exists, nobody is working on it, and it is claimable.
    Idle,
    /// Claimed by a live agent under a lease.
    InProgress,
    /// Not claimable; something outside the current work must move first.
    Blocked,
    /// Work finished; `verified_at` says whether a human accepted it.
    Done,
}

impl CardState {
    /// Every state, in board order.
    pub const ALL: [Self; 4] = [Self::Idle, Self::InProgress, Self::Blocked, Self::Done];

    /// The stable value used on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::InProgress => "in_progress",
            Self::Blocked => "blocked",
            Self::Done => "done",
        }
    }

    /// Parse a wire value.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

impl fmt::Display for CardState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a card is blocked: who or what has to move before work can continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockedOn {
    /// A human decision is required. This is what the board exists to surface.
    Human,
    /// Another card must finish first; [`Card::depends_on`] names it.
    Dependency,
    /// An agent paused its own work with the intent to resume later.
    SelfPause,
}

impl BlockedOn {
    /// Every reason, in board order.
    pub const ALL: [Self; 3] = [Self::Human, Self::Dependency, Self::SelfPause];

    /// The stable value used on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Dependency => "dependency",
            Self::SelfPause => "self_pause",
        }
    }

    /// Parse a wire value.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.as_str() == raw)
    }
}

impl fmt::Display for BlockedOn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A broken invariant: the card is in a shape the machine never produces.
///
/// This is a bug signal, not a user error — either a database row was written
/// by something other than [`apply`](crate::state::apply), or a migration went wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invariant {
    /// `in_progress` without an owner: nobody to blame and nobody to bill.
    RunningWithoutOwner,
    /// `in_progress` without a lease: the card can never be reclaimed.
    RunningWithoutLease,
    /// A lease outside `in_progress`: the card would silently expire.
    LeaseOutsideProgress,
    /// `idle` while someone owns it, or while it claims to be blocked.
    IdleIsNotClean,
    /// `blocked` without saying why.
    BlockedWithoutReason,
    /// Blocking metadata on a card that is not blocked.
    BlockingOutsideBlocked,
    /// `depends_on` set without `BlockedOn::Dependency`, or the reverse.
    DependencyMismatch,
    /// Verified while not `done`.
    VerifiedOutsideDone,
    /// A review annotation on a card that is not `done`.
    ReviewOutsideDone,
    /// Some review fields set without the rest: a half-written annotation.
    ReviewIncomplete,
    /// Versions start at 1 and only move forward.
    VersionZero,
    /// `updated_at` before `created_at`.
    TimeTravel,
}

impl fmt::Display for Invariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::RunningWithoutOwner => "in_progress card has no owner",
            Self::RunningWithoutLease => "in_progress card has no lease and can never be reclaimed",
            Self::LeaseOutsideProgress => "lease set on a card that is not in_progress",
            Self::IdleIsNotClean => "idle card still carries an owner or blocking metadata",
            Self::BlockedWithoutReason => "blocked card has no reason",
            Self::BlockingOutsideBlocked => "blocking metadata on a card that is not blocked",
            Self::DependencyMismatch => {
                "depends_on must be set exactly when blocked_on is dependency"
            }
            Self::VerifiedOutsideDone => "verified_at set on a card that is not done",
            Self::ReviewOutsideDone => "review annotation on a card that is not done",
            Self::ReviewIncomplete => "review annotation is missing one of its fields",
            Self::VersionZero => "card version must start at 1",
            Self::TimeTravel => "updated_at is before created_at",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Invariant {}

/// One unit of work tracked by the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// Stable identity chosen by whoever created the card.
    pub id: CardId,
    /// Current state.
    pub state: CardState,
    /// Agent holding the card, kept on `done` and `blocked` for attribution.
    pub owner: Option<AgentId>,
    /// When the current lease lapses; only meaningful in `in_progress`.
    pub lease_expires_at: Option<Timestamp>,
    /// Why the card is blocked.
    pub blocked_on: Option<BlockedOn>,
    /// Human-readable explanation, mandatory while blocked.
    pub blocked_reason: Option<String>,
    /// The card that must finish first, when `blocked_on` is `dependency`.
    pub depends_on: Option<CardId>,
    /// How many times the card has been claimed.
    pub attempts: u32,
    /// How many times a `done` card was rejected and sent back.
    pub reopens: u32,
    /// Optimistic concurrency token; every accepted transition increments it.
    pub version: u64,
    /// Set when a human accepted the finished work.
    pub verified_at: Option<Timestamp>,
    /// Agent that reviewed the finished work. An annotation, not a transition.
    pub reviewed_by: Option<AgentId>,
    /// When the review was recorded.
    pub reviewed_at: Option<Timestamp>,
    /// Card version the reviewer read; a later transition makes it stale.
    pub reviewed_version: Option<u64>,
    /// What the reviewer ran, read and did not check.
    pub evidence: Option<String>,
    /// Creation time.
    pub created_at: Timestamp,
    /// Last accepted transition.
    pub updated_at: Timestamp,
}

impl Card {
    /// A brand-new card: idle, unowned, version 1.
    pub fn new(id: CardId, now: Timestamp) -> Self {
        Self {
            id,
            state: CardState::Idle,
            owner: None,
            lease_expires_at: None,
            blocked_on: None,
            blocked_reason: None,
            depends_on: None,
            attempts: 0,
            reopens: 0,
            version: 1,
            verified_at: None,
            reviewed_by: None,
            reviewed_at: None,
            reviewed_version: None,
            evidence: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Check every invariant. Called at the start and the end of every
    /// transition, so a bad row can never be silently propagated.
    pub fn check_invariants(&self) -> Result<(), Invariant> {
        let running = self.state == CardState::InProgress;
        let blocked = self.state == CardState::Blocked;

        if self.version == 0 {
            return Err(Invariant::VersionZero);
        }
        if self.updated_at < self.created_at {
            return Err(Invariant::TimeTravel);
        }
        if running && self.owner.is_none() {
            return Err(Invariant::RunningWithoutOwner);
        }
        if running && self.lease_expires_at.is_none() {
            return Err(Invariant::RunningWithoutLease);
        }
        if !running && self.lease_expires_at.is_some() {
            return Err(Invariant::LeaseOutsideProgress);
        }
        if self.state == CardState::Idle
            && (self.owner.is_some()
                || self.blocked_on.is_some()
                || self.blocked_reason.is_some()
                || self.depends_on.is_some())
        {
            return Err(Invariant::IdleIsNotClean);
        }
        if blocked && self.blocked_reason.as_deref().is_none_or(str::is_empty) {
            return Err(Invariant::BlockedWithoutReason);
        }
        if !blocked && (self.blocked_on.is_some() || self.blocked_reason.is_some()) {
            return Err(Invariant::BlockingOutsideBlocked);
        }
        if (self.blocked_on == Some(BlockedOn::Dependency)) != self.depends_on.is_some() {
            return Err(Invariant::DependencyMismatch);
        }
        if self.verified_at.is_some() && self.state != CardState::Done {
            return Err(Invariant::VerifiedOutsideDone);
        }
        let review_fields = [
            self.reviewed_by.is_some(),
            self.reviewed_at.is_some(),
            self.reviewed_version.is_some(),
            self.evidence.is_some(),
        ];
        if review_fields.iter().any(|set| *set) && self.state != CardState::Done {
            return Err(Invariant::ReviewOutsideDone);
        }
        if review_fields.iter().any(|set| *set) && !review_fields.iter().all(|set| *set) {
            return Err(Invariant::ReviewIncomplete);
        }
        Ok(())
    }

    /// True when the review annotation still describes the current version.
    ///
    /// A review does not bump `version` or `updated_at`; a transition does and
    /// also clears the annotation. The predicate is one query so callers cannot
    /// forget half the rule: the version matches and the annotation is not older
    /// than the last transition (equal is allowed because both are unix seconds).
    pub fn review_is_current(&self) -> bool {
        self.reviewed_by.is_some()
            && self.reviewed_version == Some(self.version)
            && self.reviewed_at.is_some_and(|at| at >= self.updated_at)
    }

    /// True when the card looks abandoned: claimed, but the lease has lapsed.
    ///
    /// The machine turns this into `idle` through [`settle`](crate::state::settle);
    /// the board shows it as the `off-trail` column.
    pub fn is_off_trail(&self, now: Timestamp) -> bool {
        self.state == CardState::InProgress
            && self.lease_expires_at.is_some_and(|expires| expires <= now)
    }
}
