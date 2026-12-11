//! A board made of the repository's own files: `trailchart/<project>/cards/`.
//!
//! This is the third transport, and the weakest promise: there is no server, no
//! database, no token and no lease. What it keeps is the state machine, an
//! exclusive lock around every write on one machine, and git as the arbitration
//! between machines. It is reachable only through an explicit `--source files`;
//! the database stays the default until the flip ships on its own card.

mod card;
mod history;
mod lock;
mod number;
mod read;
mod write;

use std::path::Path;

use trailchart_state::{Actor, CardEvent, Command};
use trailchart_store::{Board, CardView, Outcome, Project, Scope, TokenRow};

use crate::backend::{Backend, TokenTarget};
use crate::error::CliError;
use crate::repo::{self, Repo};
use crate::util;

/// A backend that reads and writes the repository's card files.
pub struct Files {
    repo: Repo,
    project: Option<String>,
    now: i64,
}

impl Files {
    /// Work on the repository found at or above the working directory.
    pub fn open(project: Option<String>) -> Result<Self, CliError> {
        Ok(Self {
            repo: repo::locate(None)?,
            project,
            now: util::now(),
        })
    }

    /// The project the caller narrowed to, when there is exactly one.
    fn slug(&self) -> Result<String, CliError> {
        crate::pick_project(self.project.as_deref(), &self.repo)
    }

    /// Whether a card id belongs to the project this session was narrowed to.
    fn in_scope(&self, slug: &str) -> bool {
        self.project.as_deref().is_none_or(|want| want == slug)
    }
}

impl Backend for Files {
    fn describe(&self) -> String {
        match self.project() {
            Some(project) => format!(
                "repository files: {} (project {project})",
                self.repo.root().display()
            ),
            None => format!("repository files: {}", self.repo.root().display()),
        }
    }

    fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }

    fn is_file_board(&self) -> bool {
        true
    }

    fn create(&mut self, id: &str, title: &str, body: Option<&str>) -> Result<CardView, CliError> {
        write::create(self, id, title, body)
    }

    fn create_in(
        &mut self,
        _project: &str,
        _id: &str,
        _title: &str,
        _body: Option<&str>,
    ) -> Result<CardView, CliError> {
        // Unreachable: `import` refuses a file board before it gets here. Saying
        // so beats a panic if a caller ever forgets the guard.
        Err(CliError::Rejected(
            "a file board has no second side to import into: the files are the board".to_owned(),
        ))
    }

    fn create_numbered(
        &mut self,
        dir: Option<&Path>,
        title: &str,
        body: Option<&str>,
    ) -> Result<Option<CardView>, CliError> {
        Ok(Some(write::create_numbered(self, dir, title, body)?))
    }

    fn projects(&mut self) -> Result<Vec<Project>, CliError> {
        read::projects(self)
    }

    fn create_project(&mut self, slug: &str, title: Option<&str>) -> Result<Project, CliError> {
        let project = self.repo.create(slug, title)?;
        Ok(Project {
            slug: project.file.slug,
            title: project.file.title,
            cards: 0,
        })
    }

    fn get(&mut self, id: &str) -> Result<Option<CardView>, CliError> {
        read::get(self, id)
    }

    fn all(&mut self) -> Result<Vec<CardView>, CliError> {
        read::all(self)
    }

    fn board(&mut self) -> Result<Board, CliError> {
        Ok(Board::sort(read::all(self)?, self.now))
    }

    fn apply(
        &mut self,
        actor: &Actor,
        id: &str,
        command: &Command,
        _event_id: &str,
    ) -> Result<Outcome, CliError> {
        write::apply(self, actor, id, command)
    }

    fn history(&mut self, id: &str) -> Result<Option<Vec<String>>, CliError> {
        Ok(Some(history::log(self, id)?))
    }

    fn settle(&mut self) -> Result<Vec<CardEvent>, CliError> {
        Err(CliError::Rejected(
            "file mode has no leases: nothing expires on its own, and a stale claim stays visible as claimed_at; releasing it is an explicit verb"
                .to_owned(),
        ))
    }

    fn events(
        &mut self,
        _card: Option<&str>,
        _actor: Option<&str>,
        _since: Option<i64>,
        _limit: u32,
    ) -> Result<Vec<CardEvent>, CliError> {
        // A file keeps no event log by decision: git is the history, and the
        // card is the state. `tt show` still prints creation from `created`.
        Ok(Vec::new())
    }

    fn add_token(
        &mut self,
        _agent: &str,
        _scope: Scope,
        _project: Option<&str>,
    ) -> Result<String, CliError> {
        Err(no_tokens())
    }

    fn revoke_tokens(&mut self, _target: TokenTarget<'_>) -> Result<usize, CliError> {
        Err(no_tokens())
    }

    fn tokens(&mut self) -> Result<Vec<TokenRow>, CliError> {
        Err(no_tokens())
    }
}

fn no_tokens() -> CliError {
    CliError::Rejected(
        "file mode has no tokens: --as is unauthenticated here, and nothing enforces it".to_owned(),
    )
}

#[cfg(test)]
mod tests;
