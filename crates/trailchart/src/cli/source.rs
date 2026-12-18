//! Where the data lives once flags, environment and defaults are resolved.

use std::path::Path;

use crate::cli::args::{Cli, Source};
use crate::cli::backend::Backend;
#[cfg(feature = "remote")]
use crate::cli::backend::Remote;
use crate::cli::error::CliError;

/// Where the data lives once flags, environment and defaults are resolved.
///
/// Precedence is fixed and never inferred: an explicit `--source`/`TT_SOURCE`
/// decides, and a contradiction with `--db`/`--server` is a usage error naming
/// both rather than a quiet winner. With nothing explicit, `--server` comes
/// first, then `--db`, and only then this repository's files — which is why
/// setting `TT_DB` in a checkout keeps using the database even though
/// `trailchart/` is right there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Choice {
    /// `trailchart/<project>/cards/` at or above the working directory.
    Files,
    /// A SQLite database: `--db`, or the default path.
    Database,
    /// An HTTP server at this base URL.
    Remote(String),
}

pub(super) fn choose(
    source: Option<Source>,
    db: Option<&Path>,
    server: Option<&str>,
) -> Result<Choice, CliError> {
    // An empty TT_SERVER means "no server", so `TT_SERVER= tt ...` works.
    let server = server.map(str::trim).filter(|base| !base.is_empty());
    match (source, db, server) {
        (Some(Source::Files), Some(path), _) => Err(CliError::Invalid(format!(
            "--source files and --db {} name different boards: --source/TT_SOURCE asks for the repository's files, --db/TT_DB for a database; pass one",
            path.display()
        ))),
        (Some(Source::Files), None, Some(base)) => Err(CliError::Invalid(format!(
            "--source files and --server {base} name different boards: --source/TT_SOURCE asks for the repository's files, --server/TT_SERVER for a server; pass one"
        ))),
        (Some(Source::Db), _, Some(base)) => Err(CliError::Invalid(format!(
            "--source db and --server {base} name different boards: --source/TT_SOURCE asks for a database, --server/TT_SERVER for a server; pass one"
        ))),
        (Some(Source::Files), None, None) => Ok(Choice::Files),
        // `--source db` keeps the old behaviour explicit, with `--db` or the
        // default path; `--server` was refused above.
        (Some(Source::Db), _, None) => Ok(Choice::Database),
        (None, _, Some(base)) => Ok(Choice::Remote(base.to_owned())),
        (None, Some(_), None) => Ok(Choice::Database),
        (None, None, None) => Ok(Choice::Files),
    }
}

/// The client half, compiled only when the feature is on.
///
/// A build without it still understands `--server` far enough to say what is missing: a
/// silent fallback to the files would write a board nobody asked for, in a directory the
/// caller thought was a cache.
#[cfg(feature = "remote")]
pub(super) fn remote_backend(base: &str, cli: &Cli) -> Result<Box<dyn Backend>, CliError> {
    let token = cli
        .token
        .clone()
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| CliError::Invalid("server mode needs --token or TT_TOKEN".to_owned()))?;
    Ok(Box::new(Remote::new(base, token, cli.project.clone())?))
}

#[cfg(not(feature = "remote"))]
pub(super) fn remote_backend(base: &str, _cli: &Cli) -> Result<Box<dyn Backend>, CliError> {
    Err(CliError::Invalid(format!(
        "this build has no HTTP client: rebuild with --features remote to talk to {base}, \
         or drop --server to work on the files"
    )))
}
