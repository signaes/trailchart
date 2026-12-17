//! The single-machine backend: the CLI is the only process.

use std::path::PathBuf;

use crate::state::{Actor, CardEvent, Command};
use crate::store::{Board, CardView, DEFAULT_PROJECT, Outcome, Project, Scope, Store, TokenRow};

use crate::cli::backend::{Backend, TokenTarget};
use crate::cli::error::CliError;
use crate::cli::util;

/// A backend that talks straight to SQLite.
pub struct Local {
    store: Store,
    path: PathBuf,
    project: Option<String>,
    now: i64,
}

impl Local {
    /// Open (creating if needed) the database at `path`.
    pub fn open(path: PathBuf, project: Option<String>) -> Result<Self, CliError> {
        let store = Store::open(&path)?;
        Ok(Self {
            store,
            path,
            project,
            now: util::now(),
        })
    }
}

impl Backend for Local {
    fn describe(&self) -> String {
        match self.project() {
            Some(project) => format!(
                "local database: {} (project {project})",
                self.path.display()
            ),
            None => format!("local database: {}", self.path.display()),
        }
    }

    fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }

    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError> {
        let project = self.project.as_deref().unwrap_or(DEFAULT_PROJECT);
        Ok(self.store.create(project, id, title, body, self.now)?)
    }

    fn create_in(
        &mut self,
        project: &str,
        id: &str,
        title: &str,
        body: Option<&str>,
    ) -> Result<CardView, CliError> {
        Ok(self.store.create(project, id, title, body, self.now)?)
    }

    fn projects(&mut self) -> Result<Vec<Project>, CliError> {
        Ok(self.store.projects()?)
    }

    fn create_project(&mut self, slug: &str, title: Option<&str>) -> Result<Project, CliError> {
        Ok(self.store.create_project(slug, title, self.now)?)
    }

    fn get(&mut self, id: &str) -> Result<Option<CardView>, CliError> {
        Ok(self.store.get(id)?)
    }

    fn all(&mut self) -> Result<Vec<CardView>, CliError> {
        Ok(self.store.all(self.project.as_deref())?)
    }

    fn board(&mut self) -> Result<Board, CliError> {
        Ok(self.store.board(self.project.as_deref(), self.now)?)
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
        Ok(self.store.settle(self.project.as_deref(), self.now)?)
    }

    fn review(
        &mut self,
        reviewer: &crate::state::AgentId,
        id: &str,
        expected_version: u64,
        evidence: &str,
        event_id: &str,
    ) -> Result<Outcome, CliError> {
        Ok(self
            .store
            .review(id, reviewer, expected_version, evidence, event_id, self.now)?)
    }

    fn reject_review(
        &mut self,
        reviewer: &crate::state::AgentId,
        id: &str,
        expected_version: u64,
        reason: &str,
        event_id: &str,
    ) -> Result<Outcome, CliError> {
        Ok(self
            .store
            .reject_review(id, reviewer, expected_version, reason, event_id, self.now)?)
    }

    fn events(
        &mut self,
        card: Option<&str>,
        actor: Option<&str>,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<CardEvent>, CliError> {
        Ok(self.store.events(card, actor, since, limit)?)
    }

    fn add_token(
        &mut self,
        agent: &str,
        scope: Scope,
        project: Option<&str>,
    ) -> Result<String, CliError> {
        Ok(self.store.add_token(agent, scope, project, self.now)?)
    }

    fn revoke_tokens(&mut self, target: TokenTarget<'_>) -> Result<usize, CliError> {
        Ok(match target {
            TokenTarget::Agent(agent) => self.store.revoke_token(agent, self.now)?,
            TokenTarget::Handle(handle) => self.store.revoke_token_by_handle(handle, self.now)?,
        })
    }

    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError> {
        Ok(self.store.tokens()?)
    }
}
