//! A request to move a card.

use crate::state::card::{BlockedOn, LeaseSecs};
use crate::state::id::CardId;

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
