//! Errors the store can return.

use std::fmt;

use trailchart_state::TransitionError;

/// Everything that can go wrong between the CLI and the database.
#[derive(Debug)]
pub enum StoreError {
    /// No card with that id.
    NotFound(String),
    /// No project with that slug.
    NoProject(String),
    /// No token with that handle.
    NoToken(String),
    /// Something with that name already exists; carries `card 'x'` or
    /// `project 'x'`.
    Duplicate(String),
    /// The caller's version was stale.
    Conflict {
        /// Version the caller sent.
        expected: u64,
        /// Version the card actually has.
        actual: u64,
    },
    /// The state machine refused the command.
    Rejected(TransitionError),
    /// The input is not usable.
    Invalid(String),
    /// The row on disk cannot be interpreted.
    Corrupt(String),
    /// No such token, or it was revoked.
    Unauthorized,
    /// SQLite said no.
    Db(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(id) => write!(f, "no card '{id}'"),
            Self::NoProject(slug) => write!(f, "no project '{slug}'"),
            Self::NoToken(handle) => write!(f, "no token '{handle}'"),
            Self::Duplicate(what) => write!(f, "{what} already exists"),
            Self::Conflict { expected, actual } => write!(
                f,
                "card moved since you read it (you had version {expected}, it is {actual}); re-read and retry"
            ),
            Self::Rejected(e) => write!(f, "{e}"),
            Self::Invalid(why) => write!(f, "{why}"),
            Self::Corrupt(why) => write!(f, "stored data is not usable: {why}"),
            Self::Unauthorized => f.write_str("missing, unknown or revoked token"),
            Self::Db(why) => write!(f, "database error: {why}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Db(err.to_string())
    }
}

/// Map a state-machine error onto the store's vocabulary, keeping version
/// conflicts distinguishable so callers can retry intelligently.
pub(crate) fn classify(err: TransitionError) -> StoreError {
    match err {
        TransitionError::VersionConflict { expected, actual } => {
            StoreError::Conflict { expected, actual }
        }
        other => StoreError::Rejected(other),
    }
}
