//! A board made of the repository's own files: `trailchart/<project>/cards/`.
//!
//! This is the third transport, and the weakest promise: there is no server, no
//! database, no token and no lease. What it keeps is the state machine, an
//! exclusive lock around every write on one machine, and git as the arbitration
//! between machines. It is the default when neither `--db` nor `--server` is
//! named; `--source db` asks for the database and `--source files` asks for this
//! one, and a contradiction between an explicit source and a flag is a usage
//! error rather than a winner.

mod card;
mod history;
mod lock;
mod number;
mod read;
mod write;

use std::path::Path;

use crate::state::{Actor, CardEvent, CardState, Command};
use crate::store::{Board, CardView, Outcome, Project, Scope, TokenRow};

use crate::cli::backend::{Backend, Reclaimed, TokenTarget};
use crate::cli::error::CliError;
use crate::cli::repo::{self, Repo};
use crate::cli::util;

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
        crate::cli::pick_project(self.project.as_deref(), &self.repo)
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

    fn review(
        &mut self,
        reviewer: &crate::state::AgentId,
        id: &str,
        expected_version: u64,
        evidence: &str,
        _event_id: &str,
    ) -> Result<Outcome, CliError> {
        write::review(self, reviewer, id, expected_version, evidence)
    }

    fn reject_review(
        &mut self,
        reviewer: &crate::state::AgentId,
        id: &str,
        expected_version: u64,
        reason: &str,
        _event_id: &str,
    ) -> Result<Outcome, CliError> {
        write::reject_review(self, reviewer, id, expected_version, reason)
    }

    fn settle(&mut self) -> Result<Vec<CardEvent>, CliError> {
        Err(CliError::Rejected(
            "file mode has no leases: nothing expires on its own, so a stale claim is cleared by `tt take --reclaim <age>` or `tt force-release <id> --reason <why>`".to_owned(),
        ))
    }

    /// Clear the claims a file can prove are old: `claimed_at` older than
    /// `before`. A card held without a recorded instant cannot be shown to be
    /// stale, so it is left alone; `tt check` is where a file that lies about
    /// its own shape is caught.
    fn reclaim_stale(&mut self, before: i64, reason: &str) -> Result<Vec<Reclaimed>, CliError> {
        let mut cleared = Vec::new();
        for slug in read::slugs(self)? {
            let project = self.repo.load(&slug)?;
            let stale: Vec<(String, i64)> = project
                .cards
                .iter()
                .filter(|doc| doc.meta.state == CardState::InProgress)
                .filter_map(|doc| {
                    let at = crate::protocol::parse_stamp(doc.meta.claimed_at.as_deref()?)?;
                    (at < before).then(|| (doc.meta.id.clone(), at))
                })
                .collect();
            for (id, claimed_at) in stale {
                // The machine still decides: `force-release` is legal from
                // `in_progress` and is the same edge a human takes by hand.
                write::apply(self, &Actor::Human, &id, &Command::force_release(reason, 1))?;
                cleared.push(Reclaimed { id, claimed_at });
            }
        }
        Ok(cleared)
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
        "file mode has no tokens: `--as` is unauthenticated here and nothing enforces it; --db or --server is a board that authenticates".to_owned(),
    )
}

#[cfg(test)]
mod tests;
