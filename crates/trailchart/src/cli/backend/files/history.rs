//! `tt log` on a file board: the card file's own git history.
//!
//! A file keeps no event log. The commits that touched the card are the story:
//! who changed it, when, and why — as much as git was told. `--follow` keeps a
//! renamed or moved card on one trail.

use std::process::Command;

use super::Files;
use crate::cli::error::CliError;

/// One formatted line per commit that touched this card, newest first.
pub(super) fn log(files: &Files, id: &str) -> Result<Vec<String>, CliError> {
    let slug =
        super::card::project_of(id).ok_or_else(|| CliError::NotFound(format!("no card '{id}'")))?;
    let root = files.repo.root();
    // A pathspec relative to `root` travels through shells, worktrees and
    // symlinks better than an absolute one.
    let path = format!("{slug}/cards/{id}.md");
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "log",
            "--follow",
            "--date=short",
            "--format=%h %ad %an %s",
            "--",
        ])
        .arg(&path)
        .output()
        .map_err(|err| {
            CliError::Db(format!(
                "cannot run git for {}: {err}; file mode reads history from git",
                root.display()
            ))
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        if stderr.contains("not a git repository") {
            return Err(CliError::Rejected(format!(
                "{} is not inside a git repository, and file mode reads a card's history from git",
                root.display()
            )));
        }
        return Err(CliError::Db(format!("git log failed: {stderr}")));
    }

    let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        // A card that is not committed yet is not "no history" — say which.
        return Ok(vec![format!("no commit touches {path} yet")]);
    }
    Ok(lines)
}
