//! Which project a file verb applies to, and when copying is refused.

use crate::cli::backend::Backend;
use crate::cli::error::CliError;
use crate::cli::repo;

/// Which project a repository command applies to: the explicit one, else the
/// only project in the repository. Two projects and no `--project` is a usage
/// error naming them, because a guess would edit the wrong board.
pub(crate) fn pick_project(explicit: Option<&str>, repo: &repo::Repo) -> Result<String, CliError> {
    if let Some(slug) = explicit {
        return Ok(slug.to_owned());
    }
    let slugs = repo.projects()?;
    match slugs.len() {
        1 => Ok(slugs[0].clone()),
        0 => Err(CliError::Invalid(format!(
            "no projects in {}; name one with --project <slug>",
            repo.root().display()
        ))),
        _ => Err(CliError::Invalid(format!(
            "{} holds several projects ({}); name one with --project",
            repo.root().display(),
            slugs.join(", ")
        ))),
    }
}

/// Every project in the repository, or just the one the caller named.
///
/// The repository is the authority: a card's project is the directory it lives
/// in, so `--project` can only narrow an import or a pull to one of the
/// projects actually present. A slug that names nothing there is a typo, not a
/// filter, and it is refused instead of silently importing nothing or — worse —
/// importing into the project the client happens to be bound to.
pub(super) fn projects_to_touch(
    repo: &repo::Repo,
    explicit: Option<&str>,
) -> Result<Vec<String>, CliError> {
    let present = repo.projects()?;
    match explicit {
        Some(slug) if present.iter().any(|known| known == slug) => Ok(vec![slug.to_owned()]),
        Some(slug) => {
            let holds = if present.is_empty() {
                "no projects".to_owned()
            } else {
                format!("'{}'", present.join("', '"))
            };
            Err(CliError::Invalid(format!(
                "--project '{slug}' is not in {}: it holds {holds}",
                repo.root().display()
            )))
        }
        None => Ok(present),
    }
}

pub(super) fn require_repo(repo: &repo::Repo) -> Result<(), CliError> {
    if repo.exists() {
        Ok(())
    } else {
        Err(CliError::Invalid(format!(
            "no trailchart/ directory at {}",
            repo.root().display()
        )))
    }
}

/// Refuse a verb that copies between a board and the files when the files are
/// the board: there is no other side to copy to, and pretending would either
/// duplicate the work or silently delete it.
pub(super) fn needs_a_board(backend: &dyn Backend, verb: &str) -> Result<(), CliError> {
    if !backend.is_file_board() {
        return Ok(());
    }
    Err(CliError::Rejected(format!(
        "`{verb}` copies between a board and its files; in file mode (the default when no --db and no --server is given, or with --source files) the files are the board, so `tt new` adds a card and `tt check` validates them"
    )))
}
