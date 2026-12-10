//! The wire format: JSON in, domain types out.

use serde::Deserialize;
use trailchart_state::{BlockedOn, CardId, Command};

use crate::error::ApiError;

/// Body of `POST /api/v1/cards`.
#[derive(Debug, Deserialize)]
pub struct CreateCard {
    /// Card id.
    pub id: String,
    /// Short summary; defaults to the id.
    #[serde(default)]
    pub title: Option<String>,
    /// Longer description.
    #[serde(default)]
    pub body: Option<String>,
}

/// Body of `POST /api/v1/cards/{id}/commands`.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommandRequest {
    /// Take an idle card.
    Claim {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// Lease length in seconds.
        #[serde(default = "default_lease")]
        lease: i64,
    },
    /// Push the lease out; only the owner may.
    Renew {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// New lease length in seconds.
        #[serde(default = "default_lease")]
        lease: i64,
    },
    /// Hand a card back.
    Release {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// Why.
        #[serde(default)]
        reason: Option<String>,
    },
    /// Stop work and say what must move.
    Block {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// `human`, `dependency` or `self_pause`.
        on: String,
        /// Mandatory explanation.
        reason: String,
        /// Required with `dependency`.
        #[serde(default)]
        depends_on: Option<String>,
    },
    /// Clear a block.
    Unblock {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
    },
    /// Finish a card.
    Done {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// What was done.
        #[serde(default)]
        reason: Option<String>,
    },
    /// Reject finished work.
    Reopen {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// What was insufficient.
        reason: String,
    },
    /// Accept finished work (human only).
    Verify {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
    },
    /// Close a card the caller did themselves (human only).
    HumanDone {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// What was done.
        reason: String,
    },
    /// Override a live claim (human only).
    ForceRelease {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// Why.
        reason: String,
    },
}

/// Thirty minutes: long enough for a build, short enough that a dead agent's
/// card comes back the same afternoon.
fn default_lease() -> i64 {
    1800
}

/// A request that has been checked and translated.
pub struct ValidatedCommand {
    /// The state-machine command.
    pub command: Command,
    /// Idempotency key.
    pub event_id: String,
    /// True when only a human-scope token may send it.
    pub human_only: bool,
}

impl CommandRequest {
    /// Translate to a domain command, rejecting anything unusable.
    pub fn validate(self) -> Result<ValidatedCommand, ApiError> {
        match self {
            Self::Claim {
                expected_version,
                event_id,
                lease,
            } => Ok(ValidatedCommand {
                command: Command::claim(lease, expected_version),
                event_id,
                human_only: false,
            }),
            Self::Renew {
                expected_version,
                event_id,
                lease,
            } => Ok(ValidatedCommand {
                command: Command::renew(lease, expected_version),
                event_id,
                human_only: false,
            }),
            Self::Release {
                expected_version,
                event_id,
                reason,
            } => Ok(ValidatedCommand {
                command: Command::release(reason.as_deref(), expected_version),
                event_id,
                human_only: false,
            }),
            Self::Block {
                expected_version,
                event_id,
                on,
                reason,
                depends_on,
            } => {
                let on = BlockedOn::parse(&on).ok_or_else(|| {
                    ApiError::Invalid(format!(
                        "unknown blocker '{on}'; use human, dependency or self_pause"
                    ))
                })?;
                let depends_on = match depends_on {
                    Some(dep) => Some(
                        CardId::parse(dep)
                            .map_err(|e| ApiError::Invalid(format!("depends_on: {e}")))?,
                    ),
                    None => None,
                };
                Ok(ValidatedCommand {
                    command: Command::block(on, &reason, depends_on, expected_version),
                    event_id,
                    human_only: false,
                })
            }
            Self::Unblock {
                expected_version,
                event_id,
            } => Ok(ValidatedCommand {
                command: Command::unblock(expected_version),
                event_id,
                human_only: false,
            }),
            Self::Done {
                expected_version,
                event_id,
                reason,
            } => Ok(ValidatedCommand {
                command: Command::done(reason.as_deref(), expected_version),
                event_id,
                human_only: false,
            }),
            Self::Reopen {
                expected_version,
                event_id,
                reason,
            } => Ok(ValidatedCommand {
                command: Command::reopen(&reason, expected_version),
                event_id,
                human_only: false,
            }),
            Self::HumanDone {
                expected_version,
                event_id,
                reason,
            } => Ok(ValidatedCommand {
                command: Command::human_done(&reason, expected_version),
                event_id,
                human_only: true,
            }),
            Self::Verify {
                expected_version,
                event_id,
            } => Ok(ValidatedCommand {
                command: Command::verify(expected_version),
                event_id,
                human_only: true,
            }),
            Self::ForceRelease {
                expected_version,
                event_id,
                reason,
            } => Ok(ValidatedCommand {
                command: Command::force_release(&reason, expected_version),
                event_id,
                human_only: true,
            }),
        }
    }
}
