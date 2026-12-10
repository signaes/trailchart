//! One interface, two transports: a local SQLite file or a remote server.

mod local;
mod remote;

pub use local::Local;
pub use remote::Remote;

use trailchart_state::{Actor, CardEvent, Command};
use trailchart_store::{Board, CardView, Outcome, Project, Scope, TokenRow};

use crate::error::CliError;

/// What the CLI needs from wherever the data lives.
pub trait Backend {
    /// Human-readable description of the resolved target, for `doctor`.
    fn describe(&self) -> String;

    /// The project this backend works in, when the caller narrowed the board.
    fn project(&self) -> Option<&str>;

    /// Create a card in `idle`.
    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError>;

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

    /// Recent events.
    fn events(
        &mut self,
        card: Option<&str>,
        actor: Option<&str>,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<CardEvent>, CliError>;

    /// Mint a token.
    fn add_token(&mut self, agent: &str, scope: Scope) -> Result<String, CliError>;

    /// Revoke an agent's tokens.
    fn revoke_token(&mut self, agent: &str) -> Result<usize, CliError>;

    /// List tokens.
    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError>;
}
