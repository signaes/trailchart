//! The one error body every failure carries.

use serde::{Deserialize, Serialize};

/// The JSON body every failure carries.
///
/// The server serializes it; the CLI deserializes it. One shape means the exit
/// code and the message can never disagree about what went wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorBody {
    /// Stable machine-readable code.
    pub error: String,
    /// Human-readable explanation.
    pub message: String,
    /// Version the caller sent, for conflicts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<u64>,
    /// Version on record, for conflicts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual: Option<u64>,
}
