//! Writes: one card file, one lock, one legal transition.
//!
//! Every verb is a read-modify-write of a single file. The lock serialises it
//! against another process on the same machine; the machine decides whether the
//! edge exists at all, so file mode cannot grow a transition the board forbids.

use std::path::Path;

use crate::protocol::{CardDoc, CardMeta, CardView, format_stamp};
use crate::state::{Actor, CardState, Command};
use crate::store::Outcome;

use super::{Files, card, lock, number};
use crate::cli::error::CliError;
use crate::cli::repo;

/// Create a card with an id the caller chose, in a project that already exists.
pub(super) fn create(
    files: &Files,
    id: &str,
    title: &str,
    body: Option<&str>,
) -> Result<CardView, CliError> {
    let slug = card::project_of(id).ok_or_else(|| {
        CliError::Invalid(format!(
            "'{id}' is not a card id: file-backed cards are named '<project>-<number>'"
        ))
    })?;
    if !files.in_scope(slug) {
        return Err(CliError::Invalid(format!(
            "card '{id}' belongs to project '{slug}', not '{}'",
            files.project.as_deref().unwrap_or_default()
        )));
    }
    numbered(id, slug)?;
    let project = files.repo.load(slug)?;
    let _lock = locked(&project)?;
    if project.card_path(id).is_file() {
        return Err(CliError::Invalid(format!(
            "card '{id}' already exists in {}",
            project.dir.display()
        )));
    }
    let doc = fresh(id, title, body, files.now);
    project.write_card(&doc)?;
    Ok(card::to_view(&doc, &card::to_card(&doc, files.now)?, slug))
}

/// Create the next numbered card, scanning the directory while holding the lock.
pub(super) fn create_numbered(
    files: &Files,
    dir: Option<&Path>,
    title: &str,
    body: Option<&str>,
) -> Result<CardView, CliError> {
    let repo = match dir {
        Some(path) => repo::locate(Some(path))?,
        None => files.repo.clone(),
    };
    let slug = crate::cli::pick_project(files.project.as_deref(), &repo)?;
    let project = match repo.load(&slug) {
        Ok(project) => project,
        // `new` starts a project directory: the first card of a fresh repo.
        Err(repo::RepoError::NoProject(_)) => repo.create(&slug, None)?,
        Err(err) => return Err(err.into()),
    };
    let _lock = locked(&project)?;
    // Chosen under the lock, from a fresh listing: two `new` calls in the same
    // second must not both pick the same number.
    let project = repo.load(&slug)?;
    let id = format!("{slug}-{:04}", number::next(&project.dir, &slug)?);
    let doc = fresh(&id, title, body, files.now);
    project.write_card(&doc)?;
    Ok(card::to_view(&doc, &card::to_card(&doc, files.now)?, &slug))
}

/// Apply one command to one card file.
pub(super) fn apply(
    files: &Files,
    actor: &Actor,
    id: &str,
    command: &Command,
) -> Result<Outcome, CliError> {
    if command.expected_version() != 1 {
        return Err(CliError::Rejected(format!(
            "file mode keeps no version: a card file has none to check, so leave --version out and act on what `tt show` printed ('{id}')"
        )));
    }
    if matches!(command, Command::Renew { .. }) {
        // A renewal pushes a lease out. There is no lease here, so saying
        // "renewed" would be a lie about a deadline that does not exist.
        return Err(CliError::Rejected(
            "file mode has no leases: a claim does not expire, so there is nothing to renew; a claim that has gone stale is cleared with `tt take --reclaim <age>`".to_owned(),
        ));
    }
    let slug = card::project_of(id)
        .filter(|slug| files.in_scope(slug))
        .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
    let project = files.repo.load(slug)?;
    let _lock = locked(&project)?;
    // Re-read under the lock: another process may have moved the card while
    // this one waited, and acting on what is on disk now is the whole point.
    let project = files.repo.load(slug)?;
    let Some(doc) = project.cards.iter().find(|doc| doc.meta.id == id) else {
        return Err(CliError::NotFound(format!("no card '{id}'")));
    };
    let current = card::to_card(doc, files.now)?;
    let transition =
        crate::state::apply(&current, actor, command, files.now).map_err(CliError::from)?;
    let mut next = doc.clone();
    card::absorb(&mut next, &transition.card, files.now);
    if let Some(reason) = close_reason(command) {
        next.record_done_evidence(reason);
    }
    project.write_card(&next)?;
    Ok(Outcome {
        card: card::to_view(&next, &transition.card, slug),
        event: transition.event.into(),
        replayed: false,
    })
}

/// The `--reason` of the two verbs that close a card. File mode has no event
/// log, so this is the one text the file must keep: the evidence the close
/// carried, written into the body as `## Done evidence`.
fn close_reason(command: &Command) -> Option<&str> {
    match command {
        Command::Done {
            reason: Some(reason),
            ..
        } => Some(reason),
        Command::HumanDone { reason, .. } => Some(reason),
        _ => None,
    }
}

/// Record a review annotation on a done card file.
pub(super) fn review(
    files: &Files,
    reviewer: &crate::state::AgentId,
    id: &str,
    expected_version: u64,
    evidence: &str,
) -> Result<Outcome, CliError> {
    if expected_version != 1 {
        return Err(CliError::Rejected(format!(
            "file mode keeps no version: a card file has none to check, so leave --version out and act on what `tt show` printed ('{id}')"
        )));
    }
    if evidence.trim().is_empty() {
        return Err(CliError::Invalid(
            "review requires a non-empty --evidence (what was run, what was read, what was not checked)"
                .to_owned(),
        ));
    }
    let slug = card::project_of(id)
        .filter(|slug| files.in_scope(slug))
        .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
    let project = files.repo.load(slug)?;
    let _lock = locked(&project)?;
    let project = files.repo.load(slug)?;
    let Some(doc) = project.cards.iter().find(|doc| doc.meta.id == id) else {
        return Err(CliError::NotFound(format!("no card '{id}'")));
    };
    let current = card::to_card(doc, files.now)?;
    let (next_card, event) =
        crate::state::approve_review(&current, reviewer, expected_version, evidence, files.now)
            .map_err(CliError::from)?;
    let mut next = doc.clone();
    card::absorb(&mut next, &next_card, files.now);
    project.write_card(&next)?;
    Ok(Outcome {
        card: card::to_view(&next, &next_card, slug),
        event: event.into(),
        replayed: false,
    })
}

/// Reject a done card file back to `in_progress`.
pub(super) fn reject_review(
    files: &Files,
    reviewer: &crate::state::AgentId,
    id: &str,
    expected_version: u64,
    reason: &str,
) -> Result<Outcome, CliError> {
    if expected_version != 1 {
        return Err(CliError::Rejected(format!(
            "file mode keeps no version: a card file has none to check, so leave --version out and act on what `tt show` printed ('{id}')"
        )));
    }
    if reason.trim().is_empty() {
        return Err(CliError::Invalid(
            "review --reject requires a non-empty --reason".to_owned(),
        ));
    }
    let slug = card::project_of(id)
        .filter(|slug| files.in_scope(slug))
        .ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
    let project = files.repo.load(slug)?;
    let _lock = locked(&project)?;
    let project = files.repo.load(slug)?;
    let Some(doc) = project.cards.iter().find(|doc| doc.meta.id == id) else {
        return Err(CliError::NotFound(format!("no card '{id}'")));
    };
    let current = card::to_card(doc, files.now)?;
    let transition =
        crate::state::reject_review(&current, reviewer, expected_version, reason, files.now)
            .map_err(CliError::from)?;
    let mut next = doc.clone();
    card::absorb(&mut next, &transition.card, files.now);
    project.write_card(&next)?;
    Ok(Outcome {
        card: card::to_view(&next, &transition.card, slug),
        event: transition.event.into(),
        replayed: false,
    })
}

fn locked(project: &repo::ProjectDir) -> Result<lock::Lock, CliError> {
    let path = project.dir.join(".lock");
    lock::take(&path).map_err(|err| CliError::Db(format!("cannot lock {}: {err}", path.display())))
}

fn fresh(id: &str, title: &str, body: Option<&str>, now: i64) -> CardDoc {
    CardDoc {
        meta: CardMeta {
            id: id.to_owned(),
            title: title.to_owned(),
            state: CardState::Idle,
            owner: None,
            claimed_at: None,
            attempts: 0,
            blocked_on: None,
            blocked_reason: None,
            depends_on: Vec::new(),
            verified_at: None,
            reviewed_by: None,
            reviewed_at: None,
            reviewed_version: None,
            evidence: None,
            created: format_stamp(now),
        },
        body: body.unwrap_or_default().to_owned(),
    }
}

/// File-backed cards are numbered per project, and the number is in the path.
fn numbered(id: &str, slug: &str) -> Result<(), CliError> {
    let prefix = format!("{slug}-");
    let ok = id
        .strip_prefix(&prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()));
    if ok {
        return Ok(());
    }
    Err(CliError::Rejected(format!(
        "card '{id}' is not named '{prefix}0001'; file-backed cards are numbered per project"
    )))
}
