//! Small shared helpers: clock, ids, paths, actor names, relative times.

use std::path::PathBuf;

use trailchart_state::{Actor, AgentId};

use crate::error::CliError;

/// Unix seconds.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// A fresh idempotency key for one command.
pub fn event_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// `$XDG_DATA_HOME/trailchart/trailchart.db`, else `~/.local/share/...`.
pub fn default_db_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(dir).join("trailchart").join("trailchart.db");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("trailchart")
            .join("trailchart.db");
    }
    PathBuf::from("trailchart.db")
}

/// Resolve `--as`: `human` is the referee, anything else is an agent.
pub fn actor(name: &str) -> Result<Actor, CliError> {
    if name == "human" {
        return Ok(Actor::Human);
    }
    AgentId::parse(name)
        .map(Actor::Agent)
        .map_err(|e| CliError::Invalid(format!("--as {name}: {e}")))
}

/// `just now`, `4m`, `3h`, `2d`.
pub fn age(at: i64, now: i64) -> String {
    let delta = now.saturating_sub(at);
    if delta < 60 {
        return "just now".to_owned();
    }
    if delta < 3_600 {
        return format!("{}m", delta / 60);
    }
    if delta < 86_400 {
        return format!("{}h", delta / 3_600);
    }
    format!("{}d", delta / 86_400)
}
