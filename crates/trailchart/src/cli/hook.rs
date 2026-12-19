//! `tt hook commit-msg`: what a repository's commit-msg hook runs.
//!
//! Answered before a backend is opened, like `man` and `init`: a hook runs in
//! every repository the user commits in, and the ones with no board must exit 0
//! rather than fail to find one.

use std::path::Path;

use crate::cli::args::HookCmd;
use crate::cli::error::CliError;
use crate::cli::repo;
use crate::cli::trailer::{self, Trailers};

/// Run one hook entry point.
pub(super) fn run(cmd: &HookCmd) -> Result<(), CliError> {
    match cmd {
        HookCmd::CommitMsg { file } => commit_msg(file),
    }
}

/// Validate one commit message file against the board at or above the working
/// directory. Silent success outside a board: an unrelated repository must
/// never be blocked by a hook that happens to be on the machine.
fn commit_msg(file: &Path) -> Result<(), CliError> {
    let message = std::fs::read_to_string(file).map_err(|err| {
        CliError::Invalid(format!(
            "cannot read the commit message {}: {err}",
            file.display()
        ))
    })?;
    let repo = repo::locate(None)?;
    if !repo.exists() {
        return Ok(());
    }
    let root = repo.root().to_path_buf();
    let known = |id: &str| {
        trailer::project_of(id).is_some_and(|slug| {
            root.join(slug)
                .join("cards")
                .join(format!("{id}.md"))
                .is_file()
        })
    };
    let problems = trailer::problems(&Trailers::parse(&message), &known);
    if problems.is_empty() {
        return Ok(());
    }
    Err(CliError::Rejected(problems.join("\n")))
}
