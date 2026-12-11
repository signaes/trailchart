//! Reads: the board as the files describe it right now.
//!
//! Reads take no lock. A read that races a write sees either the old file or
//! the new one, never half of each, because a write replaces one file with one
//! `write`; git conflict is the arbitration across machines.

use crate::protocol::{CardDoc, CardView};
use crate::store::Project;

use super::{Files, card};
use crate::cli::error::CliError;

/// One card, wherever its project lives.
pub(super) fn get(files: &Files, id: &str) -> Result<Option<CardView>, CliError> {
    let Some(slug) = card::project_of(id) else {
        return Ok(None);
    };
    if !files.in_scope(slug) {
        return Ok(None);
    }
    let project = match files.repo.load(slug) {
        Ok(project) => project,
        Err(crate::cli::repo::RepoError::NoProject(_)) => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let Some(doc) = project.cards.iter().find(|doc| doc.meta.id == id) else {
        return Ok(None);
    };
    Ok(Some(view(doc, slug, files.now)?))
}

/// Every card the session can see, in file order.
pub(super) fn all(files: &Files) -> Result<Vec<CardView>, CliError> {
    let mut views = Vec::new();
    for slug in slugs(files)? {
        let project = files.repo.load(&slug)?;
        for doc in &project.cards {
            views.push(view(doc, &slug, files.now)?);
        }
    }
    Ok(views)
}

/// Projects and how many cards each holds.
pub(super) fn projects(files: &Files) -> Result<Vec<Project>, CliError> {
    let mut out = Vec::new();
    for slug in slugs(files)? {
        let project = files.repo.load(&slug)?;
        out.push(Project {
            slug: project.file.slug,
            title: project.file.title,
            cards: u32::try_from(project.cards.len()).unwrap_or(u32::MAX),
        });
    }
    Ok(out)
}

/// The projects in scope: the pinned one, or every project in the repository.
pub(super) fn slugs(files: &Files) -> Result<Vec<String>, CliError> {
    if files.project.is_some() {
        return Ok(vec![files.slug()?]);
    }
    Ok(files.repo.projects()?)
}

fn view(doc: &CardDoc, slug: &str, now: i64) -> Result<CardView, CliError> {
    Ok(card::to_view(doc, &card::to_card(doc, now)?, slug))
}
