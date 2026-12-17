//! `POST /api/v1/cards/{id}/review`: the wire body for an approval or a rejection.
//!
//! One endpoint carries both outcomes because rejection is the same act with
//! the other result: approval annotates the done card, rejection moves it back
//! to `in_progress` with the reviewer's reason.

use serde::{Deserialize, Serialize};

use crate::protocol::command::RequestError;

/// Body of the review endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRequest {
    /// Version the reviewer read.
    pub expected_version: u64,
    /// Evidence for an approval: what was run, read, and not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// True when the review rejects the work instead of annotating it.
    #[serde(default)]
    pub reject: bool,
    /// Why the work was rejected; mandatory with `reject`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Idempotency key; a fresh one is generated when absent.
    #[serde(default)]
    pub event_id: String,
}

impl ReviewRequest {
    /// Check the body and extract the one outcome it asks for.
    pub fn validate(self) -> Result<ValidatedReview, RequestError> {
        if self.reject {
            let reason = self.reason.unwrap_or_default();
            if reason.trim().is_empty() {
                return Err(RequestError::Invalid(
                    "review --reject requires a non-empty --reason".to_owned(),
                ));
            }
            return Ok(ValidatedReview::Reject {
                expected_version: self.expected_version,
                reason,
            });
        }
        let evidence = self.evidence.unwrap_or_default();
        if evidence.trim().is_empty() {
            return Err(RequestError::Invalid(
                "review requires a non-empty --evidence (what was run, what was read, what was not checked)"
                    .to_owned(),
            ));
        }
        Ok(ValidatedReview::Approve {
            expected_version: self.expected_version,
            evidence,
        })
    }
}

/// A review request that has passed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedReview {
    /// Record an annotation on the done card.
    Approve {
        /// Version the reviewer read.
        expected_version: u64,
        /// Evidence text.
        evidence: String,
    },
    /// Reject the work back to `in_progress`.
    Reject {
        /// Version the reviewer read.
        expected_version: u64,
        /// Mandatory reason recorded in the event.
        reason: String,
    },
}
