//! Exit codes and error text the CLI promises to agents.

use std::fmt;

use crate::state::TransitionError;
use crate::store::StoreError;

/// Everything the CLI can fail with, each mapped to a stable exit code.
#[derive(Debug)]
pub enum CliError {
    /// No such card.
    NotFound(String),
    /// Someone else moved the card.
    Conflict {
        /// Version the caller sent.
        expected: u64,
        /// Version on record.
        actual: u64,
    },
    /// The state machine refused the command.
    Rejected(String),
    /// The input is not usable.
    Invalid(String),
    /// The token is missing, unknown or revoked.
    Unauthorized,
    /// The token is valid but its scope does not allow this.
    ///
    /// Only a client produces it, so a build without `remote` never constructs it — but
    /// the exit code and the message are part of the contract either way.
    #[cfg_attr(not(feature = "remote"), allow(dead_code))]
    Forbidden(String),
    /// Network or server trouble.
    #[cfg_attr(not(feature = "remote"), allow(dead_code))]
    Transport(String),
    /// Local database trouble.
    Db(String),
}

impl CliError {
    /// 0 ok, 1 usage, 2 conflict, 3 not found, 4 rejected, 5 transport/db,
    /// 6 unauthorized.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Invalid(_) => 1,
            Self::Conflict { .. } => 2,
            Self::NotFound(_) => 3,
            Self::Rejected(_) => 4,
            Self::Db(_) | Self::Transport(_) => 5,
            Self::Unauthorized => 6,
            Self::Forbidden(_) => 7,
        }
    }
}

impl From<crate::cli::repo::RepoError> for CliError {
    fn from(err: crate::cli::repo::RepoError) -> Self {
        use crate::cli::repo::RepoError;
        // Keep the sentence the repo layer wrote: a variant's payload is only
        // part of it, and a bare path is not an error message.
        let message = err.to_string();
        match err {
            RepoError::NoProject(_) => Self::NotFound(message),
            // A missing board directory is a usage mistake; a file that cannot
            // be read is a data problem; one that cannot be touched is the
            // machine, not the board.
            RepoError::NotARepo(_) => Self::Invalid(message),
            RepoError::Doc(_) => Self::Rejected(message),
            RepoError::Io(_) => Self::Db(message),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(message) => f.write_str(message),
            Self::Conflict { expected, actual } => write!(
                f,
                "card moved since you read it (you had version {expected}, it is {actual}); re-read and retry"
            ),
            Self::Rejected(msg) => f.write_str(msg),
            Self::Invalid(msg) => f.write_str(msg),
            Self::Unauthorized => f.write_str("missing, unknown or revoked token"),
            Self::Forbidden(why) => f.write_str(why),
            Self::Transport(msg) => write!(f, "cannot reach the server: {msg}"),
            Self::Db(msg) => write!(f, "database error: {msg}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<TransitionError> for CliError {
    fn from(err: TransitionError) -> Self {
        match err {
            // A conflict keeps its own exit code, because the fix is the same
            // on a file board as on any other: re-read, then retry.
            TransitionError::VersionConflict { expected, actual } => {
                Self::Conflict { expected, actual }
            }
            other => Self::Rejected(other.to_string()),
        }
    }
}

impl From<StoreError> for CliError {
    fn from(err: StoreError) -> Self {
        match err {
            StoreError::NotFound(id) => Self::NotFound(format!("no card '{id}'")),
            StoreError::NoProject(slug) => Self::NotFound(format!("no project '{slug}'")),
            StoreError::NoToken(handle) => Self::NotFound(format!("no token '{handle}'")),
            StoreError::Duplicate(what) => Self::Invalid(format!("{what} already exists")),
            StoreError::Conflict { expected, actual } => Self::Conflict { expected, actual },
            StoreError::Rejected(e) => Self::Rejected(e.to_string()),
            StoreError::Invalid(msg) => Self::Invalid(msg),
            StoreError::Corrupt(msg) => Self::Db(msg),
            StoreError::Unauthorized => Self::Unauthorized,
            StoreError::Db(msg) => Self::Db(msg),
        }
    }
}
