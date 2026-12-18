//! The check verb: validate every project file in the repository.

use std::path::Path;

use serde_json::json;

use crate::cli::context::Context;
use crate::cli::error::CliError;
use crate::cli::repo;

pub(super) fn run(cx: &Context<'_>, dir: Option<&Path>) -> Result<(), CliError> {
    let repo = repo::locate(dir)?;
    if !repo.exists() {
        return Err(CliError::Invalid(format!(
            "no trailchart/ directory at {}",
            repo.root().display()
        )));
    }
    let mut checked = 0;
    let mut problems = Vec::new();
    // The unnamed project is `main`. A board still sitting in `default/` is not
    // adopted: its slug prefixes every card id, so renaming the directory rewrites
    // the ids, and that is a decision a human makes with the diff in front of them.
    if repo.root().join("default").join("board.toml").is_file() {
        problems.push(
            "default/: the unnamed project is called main - \
             `git mv trailchart/default trailchart/main` and rename its cards \
             (default-0001 becomes main-0001); not done for you, because an id \
             rewrite is a decision, not a cleanup"
                .to_owned(),
        );
    }
    for slug in repo.projects()? {
        let project = repo.load(&slug)?;
        checked += project.cards.len();
        problems.extend(project.check().into_iter().map(|p| format!("{slug}/{p}")));
    }
    if cx.json {
        println!(
            "{}",
            json!({
                "root": repo.root().display().to_string(),
                "cards": checked,
                "problems": problems,
            })
        );
    } else if problems.is_empty() {
        println!("ok: {checked} cards in {}", repo.root().display());
    }
    if !problems.is_empty() {
        return Err(CliError::Rejected(problems.join("\n")));
    }
    Ok(())
}
