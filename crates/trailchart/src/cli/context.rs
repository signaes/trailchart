//! What every verb family shares: the resolved backend, the clock reading and
//! the output helpers.

use std::path::PathBuf;

use serde::Serialize;

use crate::cli::backend::Backend;
use crate::cli::error::CliError;

/// One resolved invocation: where the data lives, when it is, and how to answer.
pub(super) struct Context<'a> {
    pub backend: &'a mut dyn Backend,
    pub json: bool,
    pub now: i64,
    pub event_id: &'a str,
    pub db: PathBuf,
}

impl Context<'_> {
    /// Print the machine form, or the human one when `--json` is absent.
    pub fn emit<T: Serialize>(
        &self,
        value: &T,
        human: impl FnOnce() -> String,
    ) -> Result<(), CliError> {
        if self.json {
            let text = serde_json::to_string_pretty(value)
                .map_err(|e| CliError::Invalid(e.to_string()))?;
            println!("{text}");
        } else {
            println!("{}", human());
        }
        Ok(())
    }

    /// The version the card has now, unless the caller pinned one.
    pub fn expected_version(&mut self, id: &str, version: Option<u64>) -> Result<u64, CliError> {
        if let Some(version) = version {
            return Ok(version);
        }
        self.backend
            .get(id)?
            .map(|card| card.version)
            .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))
    }
}
