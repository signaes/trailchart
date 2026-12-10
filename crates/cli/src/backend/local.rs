//! The single-machine backend: the CLI is the only process.

use std::path::PathBuf;

use trailchart_state::{Actor, CardEvent, Command};
use trailchart_store::{Board, CardView, Outcome, Scope, Store, TokenRow};

use crate::backend::Backend;
use crate::error::CliError;
use crate::util;

/// A backend that talks straight to SQLite.
pub struct Local {
    store: Store,
    path: PathBuf,
    now: i64,
}

impl Local {
    /// Open (creating if needed) the database at `path`.
    pub fn open(path: PathBuf) -> Result<Self, CliError> {
        let store = Store::open(&path)?;
        Ok(Self {
            store,
            path,
            now: util::now(),
        })
    }
}

impl Backend for Local {
    fn describe(&self) -> String {
        format!("local database: {}", self.path.display())
    }

    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError> {
        Ok(self.store.create(id, title, body, self.now)?)
    }

    fn get(&mut self, id: &str) -> Result<Option<CardView>, CliError> {
        Ok(self.store.get(id)?)
    }

    fn all(&mut self) -> Result<Vec<CardView>, CliError> {
        Ok(self.store.all()?)
    }

    fn board(&mut self) -> Result<Board, CliError> {
        Ok(self.store.board(self.now)?)
    }

    fn apply(
        &mut self,
        actor: &Actor,
        id: &str,
        command: &Command,
        event_id: &str,
    ) -> Result<Outcome, CliError> {
        Ok(self.store.apply(id, actor, command, event_id, self.now)?)
    }

    fn settle(&mut self) -> Result<Vec<CardEvent>, CliError> {
        Ok(self.store.settle(self.now)?)
    }

    fn events(&mut self, card: Option<&str>, limit: u32) -> Result<Vec<CardEvent>, CliError> {
        Ok(self.store.events(card, limit)?)
    }

    fn add_token(&mut self, agent: &str, scope: Scope) -> Result<String, CliError> {
        Ok(self.store.add_token(agent, scope, self.now)?)
    }

    fn revoke_token(&mut self, agent: &str) -> Result<usize, CliError> {
        Ok(self.store.revoke_token(agent, self.now)?)
    }

    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError> {
        Ok(self.store.tokens()?)
    }
}
