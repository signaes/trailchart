//! Project verbs and the board's creation: a file board or the database schema.

use std::path::Path;

use serde_json::json;

use crate::cli::args::ProjectCmd;
use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::hooks::{self, Install};
use crate::cli::render;
use crate::protocol::BoardFile;
use crate::store::Store;

/// Create `trailchart/<slug>/` in the working directory, once.
///
/// The title is the slug with its first letter raised, because a manifest needs one and
/// `main` reads better as `Main` in `tt project ls`. Idempotent by design: `init` is a
/// thing people type twice, and the second time is not an error.
///
/// Inside a git work tree it also installs the commit-msg hook, because the
/// `Card:` invariant only holds when a fresh board starts with it and nobody
/// remembers setup steps. A conflicting hook manager prints one warning and
/// never fails the board: the board was created, and that is what `init` was for.
pub(super) fn init_file(project: Option<&str>, json: bool, no_hooks: bool) -> Result<(), CliError> {
    let slug = project.unwrap_or(crate::store::DEFAULT_PROJECT);
    let dir = Path::new("trailchart").join(slug);
    let manifest = dir.join("board.toml");
    let fresh = !manifest.is_file();
    if fresh {
        write_board(slug, &dir, &manifest)?;
    }
    let hook = if no_hooks {
        InitHook::Skipped
    } else {
        install_hook()?
    };
    if json {
        if fresh {
            println!(
                "{}",
                json!({
                    "project": slug,
                    "created": true,
                    "path": dir.display().to_string(),
                    "hooks": hook.word(),
                })
            );
        } else {
            println!(
                "{}",
                json!({ "project": slug, "created": false, "hooks": hook.word() })
            );
        }
        return Ok(());
    }
    if fresh {
        println!("board at {}/ (board.toml + cards/)", dir.display());
    } else {
        println!("trailchart/{slug}/ is already a board");
    }
    hook.report();
    Ok(())
}

/// What `init` did about the commit hook, for its output and its JSON.
enum InitHook {
    /// Written and configured.
    Installed,
    /// Already in place.
    Already,
    /// No git work tree, or `--no-hooks`.
    Skipped,
    /// Another manager owns the commit hook; the string names it.
    Conflict(String),
}

impl InitHook {
    fn word(&self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Already => "already",
            Self::Skipped => "skipped",
            Self::Conflict(_) => "conflict",
        }
    }

    fn report(&self) {
        match self {
            Self::Installed | Self::Already => {
                println!("hooks:  installed ({})", hooks::SHIM);
            }
            Self::Conflict(where_) => eprintln!(
                "hooks:  conflict: {where_} - the board was created; chain `tt hook commit-msg` into that hook by hand, or clear it and run `tt hooks install`"
            ),
            Self::Skipped => {}
        }
    }
}

fn write_board(slug: &str, dir: &Path, manifest: &Path) -> Result<(), CliError> {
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
    std::fs::write(manifest, rendered)
        .map_err(|e| CliError::Invalid(format!("could not write {}: {e}", manifest.display())))?;
    Ok(())
}

fn install_hook() -> Result<InitHook, CliError> {
    Ok(match hooks::install(Path::new("."))? {
        Install::Installed => InitHook::Installed,
        Install::Already => InitHook::Already,
        Install::Conflict(where_) => InitHook::Conflict(where_),
        Install::NotAGitRepository => InitHook::Skipped,
    })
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
