//! One error shape for every failure, with the status code agents can branch on.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use trailchart_store::StoreError;

/// What went wrong.
#[derive(Debug)]
pub enum ApiError {
    /// No token, or it is unknown or revoked.
    Unauthorized,
    /// The token's scope does not allow this.
    Forbidden(&'static str),
    /// No such card.
    NotFound(String),
    /// The caller's version is stale.
    Conflict {
        /// Version sent by the caller.
        expected: u64,
        /// Version on record.
        actual: u64,
    },
    /// The state machine refused the command.
    Rejected(String),
    /// The request is malformed.
    Invalid(String),
    /// The server could not do its job.
    Internal(String),
}

/// The JSON body every error carries.
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    /// Stable machine-readable code.
    pub error: &'static str,
    /// Human-readable explanation.
    pub message: String,
    /// Version the caller sent, for conflicts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<u64>,
    /// Version on record, for conflicts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<u64>,
}

impl ApiError {
    /// Stable code for this error.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Forbidden(_) => "forbidden",
            Self::NotFound(_) => "not_found",
            Self::Conflict { .. } => "version_conflict",
            Self::Rejected(_) => "rejected",
            Self::Invalid(_) => "invalid",
            Self::Internal(_) => "internal",
        }
    }

    fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict { .. } => StatusCode::CONFLICT,
            Self::Rejected(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Invalid(_) => StatusCode::BAD_REQUEST,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let body = ErrorBody {
            error: self.code(),
            message: match &self {
                Self::Unauthorized => "missing, unknown or revoked token".to_owned(),
                Self::Forbidden(why) => (*why).to_owned(),
                Self::NotFound(id) => format!("no card '{id}'"),
                Self::Conflict { expected, actual } => format!(
                    "card moved since you read it (you had version {expected}, it is {actual})"
                ),
                Self::Rejected(message) | Self::Invalid(message) | Self::Internal(message) => {
                    message.clone()
                }
            },
            expected: match &self {
                Self::Conflict { expected, .. } => Some(*expected),
                _ => None,
            },
            actual: match &self {
                Self::Conflict { actual, .. } => Some(*actual),
                _ => None,
            },
        };
        (status, Json(body)).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(err: StoreError) -> Self {
        match err {
            StoreError::NotFound(id) => Self::NotFound(id),
            StoreError::Duplicate(id) => Self::Invalid(format!("card '{id}' already exists")),
            StoreError::Conflict { expected, actual } => Self::Conflict { expected, actual },
            StoreError::Rejected(e) => Self::Rejected(e.to_string()),
            StoreError::Invalid(message) => Self::Invalid(message),
            StoreError::Corrupt(message) | StoreError::Db(message) => Self::Internal(message),
            StoreError::Unauthorized => Self::Unauthorized,
        }
    }
}
