//! One interface, three transports: the repository's files, a local SQLite
//! file, or a remote server.

mod files;
mod local;
#[cfg(feature = "remote")]
mod remote;

pub use files::Files;
pub use local::Local;
#[cfg(feature = "remote")]
pub use remote::Remote;

use std::path::Path;

use crate::state::{Actor, AgentId, CardEvent, Command};
use crate::store::{Board, CardView, Outcome, Project, Scope, TokenRow};
use serde::Serialize;

use crate::cli::error::CliError;

/// One claim cleared by `tt take --reclaim`.
///
/// The card is back in the pool; the instant is when the cleared claim began,
/// which is the only evidence a file board keeps that the claim went stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reclaimed {
    /// The card whose claim was cleared.
    pub id: String,
    /// When the claim that was cleared began, unix seconds.
    pub claimed_at: i64,
}

/// Which tokens a revoke names: one row by handle, or every row of an agent.
///
/// A leaked token is one row. Rotating all of an agent's tokens because one byte
/// string escaped is the failure this enum exists to avoid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenTarget<'a> {
    /// The first 8 hex characters of `token_hash`, as `tt token ls` prints them.
    Handle(&'a str),
    /// Every active token the named agent owns.
    Agent(&'a str),
}

/// What the CLI needs from wherever the data lives.
pub trait Backend {
    /// Human-readable description of the resolved target, for `doctor`.
    fn describe(&self) -> String;

    /// The project this backend works in, when the caller narrowed the board.
    fn project(&self) -> Option<&str>;

    /// Create a card in `idle` in the project the backend is bound to.
    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError>;

    /// Create a card in one named project, whatever the backend is bound to.
    ///
    /// `import` needs it: the project of a card comes from the directory the
    /// file lives in, not from `--project` on the command line. A backend that
    /// cannot name a project on create has no business being here.
    fn create_in(
        &mut self,
        project: &str,
        id: &str,
        title: &str,
        body: Option<&str>,
    ) -> Result<CardView, CliError>;

    /// Every project, with card counts.
    fn projects(&mut self) -> Result<Vec<Project>, CliError>;

    /// Create a project.
    fn create_project(&mut self, slug: &str, title: Option<&str>) -> Result<Project, CliError>;

    /// One card, or `None`.
    fn get(&mut self, id: &str) -> Result<Option<CardView>, CliError>;

    /// Every card.
    fn all(&mut self) -> Result<Vec<CardView>, CliError>;

    /// The board.
    fn board(&mut self) -> Result<Board, CliError>;

    /// Apply one command.
    fn apply(
        &mut self,
        actor: &Actor,
        id: &str,
        command: &Command,
        event_id: &str,
    ) -> Result<Outcome, CliError>;

    /// Reclaim lapsed leases.
    fn settle(&mut self) -> Result<Vec<CardEvent>, CliError>;

    /// Record a review annotation on a done card.
    fn review(
        &mut self,
        reviewer: &AgentId,
        id: &str,
        expected_version: u64,
        evidence: &str,
        event_id: &str,
    ) -> Result<Outcome, CliError>;

    /// Reject a done card back to in_progress with the reviewer's reason.
    fn reject_review(
        &mut self,
        reviewer: &AgentId,
        id: &str,
        expected_version: u64,
        reason: &str,
        event_id: &str,
    ) -> Result<Outcome, CliError>;

    /// Recent events.
    fn events(
        &mut self,
        card: Option<&str>,
        actor: Option<&str>,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<CardEvent>, CliError>;

    /// Mint a token, optionally bound to one project.
    fn add_token(
        &mut self,
        agent: &str,
        scope: Scope,
        project: Option<&str>,
    ) -> Result<String, CliError>;

    /// Revoke one token by handle, or every token of an agent.
    fn revoke_tokens(&mut self, target: TokenTarget<'_>) -> Result<usize, CliError>;

    /// List tokens.
    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError>;

    /// True when the repository's files are the board itself: no database, no
    /// server, no tokens. Commands that copy between a board and the files have
    /// nothing to copy.
    fn is_file_board(&self) -> bool {
        false
    }

    /// Clear every claim older than `before`, recording `reason` for each.
    ///
    /// A database expires a lease on its own and `settle` reclaims it, so this
    /// is file mode's explicit act: nothing there has a clock. The default
    /// refuses rather than pretending, and says which mode it is.
    fn reclaim_stale(&mut self, _before: i64, _reason: &str) -> Result<Vec<Reclaimed>, CliError> {
        Err(CliError::Invalid(
            "--reclaim is file mode only: with --db or --server a lease expires on its own and `tt take` already reclaims it"
                .to_owned(),
        ))
    }

    /// Create the next numbered card in the repository, when this backend owns
    /// the files. `Ok(None)` means the backend has no number to allocate.
    fn create_numbered(
        &mut self,
        _dir: Option<&Path>,
        _title: &str,
        _body: Option<&str>,
    ) -> Result<Option<CardView>, CliError> {
        Ok(None)
    }

    /// The card's git history, when git is where history lives.
    fn history(&mut self, _id: &str) -> Result<Option<Vec<String>>, CliError> {
        Ok(None)
    }
}
