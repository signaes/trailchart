//! Requests: what a client sends, and how it becomes a domain command.

use std::fmt;

use serde::{Deserialize, Serialize};
use trailchart_state::{BlockedOn, CardId, Command};

/// Body of `POST /api/v1/cards`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateCard {
    /// Card id.
    pub id: String,
    /// Short summary; defaults to the id.
    #[serde(default)]
    pub title: Option<String>,
    /// Longer description.
    #[serde(default)]
    pub body: Option<String>,
    /// Project the card belongs to; `default` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// Body of `POST /api/v1/cards/{id}/commands`.
///
/// The tag is `kind` and the values are the CLI verb names, so the wire and
/// `tt --help` cannot disagree about what a verb is called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Push a lease out; only the owner may.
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
    /// Close a card the caller did themselves (human only).
    HumanDone {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
        /// What was done.
        reason: String,
    },
    /// Accept finished work (human only).
    Verify {
        /// Version the caller read.
        expected_version: u64,
        /// Idempotency key.
        event_id: String,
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

impl CommandRequest {
    /// Encode a domain command into its wire form.
    ///
    /// The CLI builds every request here instead of assembling JSON by hand, so
    /// a new verb needs one arm in `from_command` and one in `validate`, in the
    /// same file, under the same tests.
    pub fn from_command(command: &Command, event_id: &str) -> Self {
        let expected_version = command.expected_version();
        let event_id = event_id.to_owned();
        match command {
            Command::Claim { lease, .. } => Self::Claim {
                expected_version,
                event_id,
                lease: *lease,
            },
            Command::Renew { lease, .. } => Self::Renew {
                expected_version,
                event_id,
                lease: *lease,
            },
            Command::Release { reason, .. } => Self::Release {
                expected_version,
                event_id,
                reason: reason.clone(),
            },
            Command::Block {
                on,
                reason,
                depends_on,
                ..
            } => Self::Block {
                expected_version,
                event_id,
                on: on.as_str().to_owned(),
                reason: reason.clone(),
                depends_on: depends_on.as_ref().map(ToString::to_string),
            },
            Command::Unblock { .. } => Self::Unblock {
                expected_version,
                event_id,
            },
            Command::Done { reason, .. } => Self::Done {
                expected_version,
                event_id,
                reason: reason.clone(),
            },
            Command::Reopen { reason, .. } => Self::Reopen {
                expected_version,
                event_id,
                reason: reason.clone(),
            },
            Command::HumanDone { reason, .. } => Self::HumanDone {
                expected_version,
                event_id,
                reason: reason.clone(),
            },
            Command::Verify { .. } => Self::Verify {
                expected_version,
                event_id,
            },
            Command::ForceRelease { reason, .. } => Self::ForceRelease {
                expected_version,
                event_id,
                reason: reason.clone(),
            },
        }
    }

    /// Translate to a domain command, rejecting anything unusable.
    pub fn validate(self) -> Result<ValidatedCommand, RequestError> {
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
                    RequestError::Invalid(format!(
                        "unknown blocker '{on}'; use human, dependency or self_pause"
                    ))
                })?;
                let depends_on = match depends_on {
                    Some(dep) => Some(
                        CardId::parse(dep)
                            .map_err(|e| RequestError::Invalid(format!("depends_on: {e}")))?,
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

/// A request that has been checked and translated.
#[derive(Debug)]
pub struct ValidatedCommand {
    /// The state-machine command.
    pub command: Command,
    /// Idempotency key.
    pub event_id: String,
    /// True when only a human-scope token may send it.
    pub human_only: bool,
}

/// A request that cannot be turned into a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestError {
    /// The body is well-formed JSON but the values are not usable.
    Invalid(String),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for RequestError {}
