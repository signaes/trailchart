//! `tt why` and `tt explain`: from a line or a commit back to the card that
//! explains it.
//!
//! Read-only and git-native, so both answer before a backend is opened: the
//! link is the `Card:` trailer, read through the same parser the commit-msg
//! hook uses, and the record is the card file under `trailchart/`.

use std::process::{Command, Output};

use crate::cli::error::CliError;
use crate::cli::repo;
use crate::cli::trailer::{self, Trailers};
use crate::protocol::CardDoc;

/// `tt why <path>[:line]`: blame the line to its commit, then explain it.
pub(super) fn why(target: &str) -> Result<(), CliError> {
    let (path, line) = split_target(target);
    let sha = blame(path, line)?;
    explain_commit(&sha)
}

/// `tt explain <rev>`: print the card this commit names and its why sections.
pub(super) fn explain(rev: &str) -> Result<(), CliError> {
    let out = git(&["rev-parse", "--verify", &format!("{rev}^{{commit}}")])?;
    if !out.status.success() {
        return Err(CliError::NotFound(format!(
            "no commit '{rev}' in this repository"
        )));
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    explain_commit(&sha)
}

/// A trailing `:<digits>` is a line number; anything else is part of the path.
fn split_target(target: &str) -> (&str, Option<&str>) {
    let numbered = target.rsplit_once(':').filter(|(path, line)| {
        !path.is_empty() && !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit())
    });
    numbered.map_or((target, None), |(path, line)| (path, Some(line)))
}

fn blame(path: &str, line: Option<&str>) -> Result<String, CliError> {
    let range = line.map(|number| format!("-L{number},{number}"));
    let mut args: Vec<&str> = vec!["blame", "--porcelain"];
    if let Some(range) = range.as_deref() {
        args.push(range);
    }
    args.extend(["--", path]);
    let out = git(&args)?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(CliError::NotFound(said));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let sha = text
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    if sha.is_empty() {
        return Err(CliError::NotFound(format!(
            "git blame printed nothing for {path}"
        )));
    }
    Ok(sha)
}

fn explain_commit(sha: &str) -> Result<(), CliError> {
    let message = message_of(sha)?;
    let trailers = Trailers::parse(&message);
    let short = short_sha(sha)?;
    let card = trailers
        .cards
        .iter()
        .map(String::as_str)
        .find(|id| !id.is_empty() && !id.eq_ignore_ascii_case("none"));
    let Some(id) = card else {
        println!("no Card: trailer on {short}");
        return Ok(());
    };
    let repo = repo::locate(None)?;
    let dir = trailer::project_of(id).map(|slug| {
        repo.root()
            .join(slug)
            .join("cards")
            .join(format!("{id}.md"))
    });
    let Some(path) = dir.filter(|path| path.is_file()) else {
        return Err(CliError::NotFound(format!(
            "Card: {id} names no card file here (expected trailchart/<project>/cards/{id}.md)"
        )));
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|err| CliError::Db(format!("cannot read {}: {err}", path.display())))?;
    let doc = CardDoc::parse(&text)
        .map_err(|err| CliError::Rejected(format!("{}: {err}", path.display())))?;
    println!("{}  ({})", doc.meta.id, doc.meta.state);
    println!("  {}", doc.meta.title);
    println!("  commit {short}");
    for line in why_sections(&doc.body) {
        println!("{line}");
    }
    Ok(())
}

/// The body lines of `## Decisions` and `## Done evidence`, verbatim, each
/// section running until the next `## ` heading.
fn why_sections(body: &str) -> Vec<&str> {
    let mut keep = false;
    let mut lines = Vec::new();
    for line in body.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            let name = heading.trim();
            keep = name == "Decisions" || name == "Done evidence";
        }
        if keep {
            lines.push(line);
        }
    }
    lines
}

fn message_of(sha: &str) -> Result<String, CliError> {
    let out = git(&["log", "-1", "--format=%B", sha])?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(CliError::Db(format!("git log failed: {said}")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}

fn short_sha(sha: &str) -> Result<String, CliError> {
    let out = git(&["rev-parse", "--short", sha])?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok(if text.is_empty() {
        sha.chars().take(7).collect()
    } else {
        text
    })
}

fn git(args: &[&str]) -> Result<Output, CliError> {
    Command::new("git")
        .args(args)
        .output()
        .map_err(|err| CliError::Invalid(format!("cannot run git: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailing_number_is_a_line_and_nothing_else_is() {
        assert_eq!(split_target("src/main.rs:12"), ("src/main.rs", Some("12")));
        assert_eq!(split_target("src/main.rs"), ("src/main.rs", None));
        assert_eq!(split_target("src/a:b.rs"), ("src/a:b.rs", None));
        assert_eq!(split_target(":12"), (":12", None));
        assert_eq!(split_target("src/main.rs:"), ("src/main.rs:", None));
    }

    #[test]
    fn only_the_two_why_sections_are_printed_verbatim() {
        let body = "Prose.\n\n## Decisions\n\n1. split - because 891 lines\n\n## Review - other\n\nread it\n\n## Done evidence\n\ncheck.sh 0\n";
        let printed = why_sections(body).join("\n");
        assert!(printed.contains("## Decisions"), "{printed}");
        assert!(printed.contains("split - because 891 lines"), "{printed}");
        assert!(printed.contains("## Done evidence"), "{printed}");
        assert!(printed.contains("check.sh 0"), "{printed}");
        assert!(!printed.contains("Review"), "{printed}");
        assert!(!printed.contains("Prose."), "{printed}");
        assert!(why_sections("no sections here").is_empty());
    }
}
