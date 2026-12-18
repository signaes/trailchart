//! File-mode verbs: copy between a board and the repository's card files.

use std::path::Path;

use serde_json::json;

use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::file_scope::{needs_a_board, pick_project, projects_to_touch, require_repo};
use crate::cli::repo;
use crate::protocol::CardView;
use crate::state::CardState;

/// The board's view turns into a card file, when its id carries the project
/// prefix and a number.
pub(super) fn card_doc(view: &CardView, slug: &str) -> Result<crate::protocol::CardDoc, CliError> {
    let prefix = format!("{slug}-");
    let numbered = view
        .id
        .strip_prefix(&prefix)
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()));
    if !numbered {
        return Err(CliError::Rejected(format!(
            "card '{}' is not named '{prefix}0001'; file-backed cards are numbered per project",
            view.id
        )));
    }
    let state = CardState::parse(&view.state).ok_or_else(|| {
        CliError::Rejected(format!(
            "card '{}' has unknown state '{}'",
            view.id, view.state
        ))
    })?;
    Ok(crate::protocol::CardDoc {
        meta: crate::protocol::CardMeta {
            id: view.id.clone(),
            title: view.title.clone(),
            state,
            owner: view.owner.clone(),
            // The board keeps a lease, not a claim instant: exporting one
            // would invent a timestamp nobody recorded.
            claimed_at: None,
            attempts: view.attempts,
            blocked_on: view.blocked_on.clone(),
            blocked_reason: view.blocked_reason.clone(),
            depends_on: view.depends_on.iter().cloned().collect(),
            verified_at: view.verified_at.map(crate::protocol::format_stamp),
            reviewed_by: view.reviewed_by.clone(),
            reviewed_at: view.reviewed_at.map(crate::protocol::format_stamp),
            reviewed_version: view.reviewed_version,
            evidence: view.evidence.clone(),
            created: crate::protocol::format_stamp(view.created_at),
        },
        body: view.body.clone().unwrap_or_default(),
    })
}

pub(super) fn export(cx: &mut Context<'_>, dir: Option<&Path>) -> Result<(), CliError> {
    needs_a_board(&*cx.backend, "export")?;
    let slug = cx
        .backend
        .project()
        .map(str::to_owned)
        .ok_or_else(|| CliError::Invalid("export needs --project <slug>".to_owned()))?;
    let views = cx.backend.all()?;
    let repo = repo::locate(dir)?;
    let project = match repo.load(&slug) {
        Ok(project) => project,
        Err(repo::RepoError::NoProject(_)) => repo.create(&slug, None)?,
        Err(err) => return Err(err.into()),
    };
    for view in &views {
        let card = card_doc(view, &slug)?;
        project.write_card(&card)?;
    }
    if cx.json {
        println!(
            "{}",
            json!({ "project": slug, "cards": views.len(), "dir": project.dir.display().to_string() })
        );
    } else {
        println!(
            "exported {} cards to {}",
            views.len(),
            project.dir.display()
        );
    }
    Ok(())
}

pub(super) fn new_card(
    cx: &mut Context<'_>,
    title: &str,
    body: Option<&str>,
    dir: Option<&Path>,
) -> Result<(), CliError> {
    // A file board has no database to create the card in: the number is
    // chosen and the file written in one locked step.
    if let Some(view) = cx.backend.create_numbered(dir, title, body)? {
        let id = view.id.clone();
        cx.emit(&view, || format!("{id} created (the files are the board)"))?;
        return Ok(());
    }
    let repo = repo::locate(dir)?;
    let slug = pick_project(cx.backend.project(), &repo)?;
    // A brand-new repository has no directory yet; `new` is the verb
    // that creates one, the same way `export` does.
    let project = match repo.load(&slug) {
        Ok(project) => project,
        Err(repo::RepoError::NoProject(_)) => repo.create(&slug, None)?,
        Err(err) => return Err(err.into()),
    };
    // The board must know the project before it can hold a card in it.
    // Creating one is a human act, so an agent on a fresh project gets
    // the same 403 it would get from `tt project new`.
    if !cx
        .backend
        .projects()?
        .iter()
        .any(|known| known.slug == slug)
    {
        cx.backend.create_project(&slug, None)?;
    }
    let id = format!("{slug}-{:04}", project.next_number());
    let view = cx.backend.create(&id, title, body)?;
    project.write_card(&card_doc(&view, &slug)?)?;
    cx.emit(&view, || {
        format!("{id} created in {} and on the board", project.dir.display())
    })?;
    Ok(())
}

pub(super) fn import(cx: &mut Context<'_>, dir: Option<&Path>) -> Result<(), CliError> {
    needs_a_board(&*cx.backend, "import")?;
    let repo = repo::locate(dir)?;
    require_repo(&repo)?;
    let (mut created, mut kept) = (0, 0);
    for slug in projects_to_touch(&repo, cx.backend.project())? {
        let project = repo.load(&slug)?;
        for doc in &project.cards {
            if cx.backend.get(&doc.meta.id)?.is_some() {
                kept += 1;
                continue;
            }
            // The project is the directory's, never the client's: a
            // multi-project repository imported with no `--project`
            // would otherwise land every card in one project.
            let prefix = format!("{slug}-");
            if !doc.meta.id.starts_with(&prefix) {
                return Err(CliError::Invalid(format!(
                    "'{}' cannot be imported into project '{slug}': cards in {} start with '{prefix}'",
                    doc.meta.id,
                    project.dir.display()
                )));
            }
            cx.backend.create_in(
                &slug,
                &doc.meta.id,
                &doc.meta.title,
                Some(doc.body.as_str()),
            )?;
            created += 1;
        }
    }
    if cx.json {
        println!("{}", json!({ "created": created, "already": kept }));
    } else {
        println!("imported {created} cards, {kept} already on the board");
    }
    Ok(())
}

pub(super) fn pull(cx: &mut Context<'_>, dir: Option<&Path>) -> Result<(), CliError> {
    let repo = repo::locate(dir)?;
    require_repo(&repo)?;
    if cx.backend.is_file_board() {
        // The files are both ends of the copy: there is no second side
        // to pull from. Say so, with the counters a script already
        // parses, rather than report a pull that never ran.
        if cx.json {
            println!("{}", json!({ "updated": 0, "absent": 0 }));
        } else {
            println!("nothing to pull: the files are the board");
        }
        return Ok(());
    }
    let (mut updated, mut missing) = (0, 0);
    for slug in projects_to_touch(&repo, cx.backend.project())? {
        let project = repo.load(&slug)?;
        for mut doc in project.cards.clone() {
            match cx.backend.get(&doc.meta.id)? {
                Some(view) => {
                    if repo::absorb(&mut doc, &view) {
                        project.write_card(&doc)?;
                        updated += 1;
                    }
                }
                None => missing += 1,
            }
        }
    }
    if cx.json {
        println!("{}", json!({ "updated": updated, "absent": missing }));
    } else {
        println!("pulled into {updated} cards, {missing} not on the board");
    }
    Ok(())
}
