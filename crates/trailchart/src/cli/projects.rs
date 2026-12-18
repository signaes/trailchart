//! Project verbs and the board's creation: a file board or the database schema.

use std::path::Path;

use serde_json::json;

use crate::cli::args::ProjectCmd;
use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::render;
use crate::protocol::BoardFile;
use crate::store::Store;

/// Create `trailchart/<slug>/` in the working directory, once.
///
/// The title is the slug with its first letter raised, because a manifest needs one and
/// `main` reads better as `Main` in `tt project ls`. Idempotent by design: `init` is a
/// thing people type twice, and the second time is not an error.
pub(super) fn init_file(project: Option<&str>, json: bool) -> Result<(), CliError> {
    let slug = project.unwrap_or(crate::store::DEFAULT_PROJECT);
    let dir = Path::new("trailchart").join(slug);
    let manifest = dir.join("board.toml");
    if manifest.is_file() {
        if json {
            println!("{}", json!({ "project": slug, "created": false }));
        } else {
            println!("trailchart/{slug}/ is already a board");
        }
        return Ok(());
    }
    std::fs::create_dir_all(dir.join("cards"))
        .map_err(|e| CliError::Invalid(format!("could not create {}: {e}", dir.display())))?;
    let mut chars = slug.chars();
    let title = match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => return Err(CliError::Invalid("a project needs a name".to_owned())),
    };
    let board = BoardFile::new(slug, &title);
    let rendered = board
        .render()
        .map_err(|e| CliError::Invalid(format!("could not write {}: {e}", manifest.display())))?;
    std::fs::write(&manifest, rendered)
        .map_err(|e| CliError::Invalid(format!("could not write {}: {e}", manifest.display())))?;
    if json {
        println!(
            "{}",
            json!({ "project": slug, "created": true, "path": dir.display().to_string() })
        );
    } else {
        println!("board at {}/ (board.toml + cards/)", dir.display());
    }
    Ok(())
}

/// Create the database and its schema, when the database was asked for.
pub(super) fn init_db(cx: &Context<'_>) -> Result<(), CliError> {
    Store::open(&cx.db)?;
    if cx.json {
        println!("{}", json!({ "db": cx.db.display().to_string() }));
    } else {
        println!("{}", cx.db.display());
    }
    Ok(())
}

/// Run one project verb.
pub(super) fn run(cx: &mut Context<'_>, cmd: ProjectCmd) -> Result<(), CliError> {
    match cmd {
        ProjectCmd::New { slug, title } => {
            let project = cx.backend.create_project(&slug, title.as_deref())?;
            cx.emit(&project, || format!("project '{}' created", project.slug))?;
        }
        ProjectCmd::Ls => {
            let list = cx.backend.projects()?;
            cx.emit(&list, || render::projects(&list))?;
        }
    }
    Ok(())
}
