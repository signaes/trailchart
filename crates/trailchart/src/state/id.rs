//! Validated identifier newtypes.
//!
//! Identifiers end up in event logs, SQLite rows and CLI arguments, so they are
//! constrained to a boring charset at the boundary instead of being validated
//! in five places downstream.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Why a raw string cannot be used as an identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdError {
    /// The input was empty.
    Empty,
    /// The input exceeded the byte limit.
    TooLong(usize),
    /// The input contained a character outside `A-Z a-z 0-9 . _ : -`.
    InvalidChar(char),
}

impl fmt::Display for IdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("identifier is empty"),
            Self::TooLong(len) => write!(f, "identifier is {len} bytes, limit is {MAX_LEN}"),
            Self::InvalidChar(c) => {
                write!(f, "identifier contains {c:?}; allowed: A-Z a-z 0-9 . _ : -")
            }
        }
    }
}

impl std::error::Error for IdError {}

const MAX_LEN: usize = 64;

fn is_allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-')
}

fn validate(raw: &str) -> Result<(), IdError> {
    if raw.is_empty() {
        return Err(IdError::Empty);
    }
    if raw.len() > MAX_LEN {
        return Err(IdError::TooLong(raw.len()));
    }
    match raw.chars().find(|c| !is_allowed(*c)) {
        Some(c) => Err(IdError::InvalidChar(c)),
        None => Ok(()),
    }
}

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Parse and validate an identifier.
            pub fn parse(raw: impl Into<String>) -> Result<Self, IdError> {
                let raw = raw.into();
                validate(&raw)?;
                Ok(Self(raw))
            }

            /// Borrow the identifier as a string slice.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = IdError;

            fn try_from(raw: String) -> Result<Self, Self::Error> {
                Self::parse(raw)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_type!(
    /// Identity of a card, e.g. `demo-rounding`.
    CardId
);
id_type!(
    /// Identity of an agent that claims work, e.g. `hermes` or `opencode-demo`.
    AgentId
);
