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

/// Parse `--since`: `30m`, `12h`, `7d`, `2026-12-01` or a full ISO instant.
pub fn since(text: &str, now: i64) -> Result<i64, CliError> {
    let invalid = || {
        CliError::Invalid(format!(
            "--since {text}: expected 30m, 12h, 7d, 2026-12-01 or 2026-12-01T10:00:00Z"
        ))
    };
    if let Some((number, unit)) = text.split_at_checked(text.len().saturating_sub(1)) {
        let seconds = match unit {
            "m" => Some(60),
            "h" => Some(3_600),
            "d" => Some(86_400),
            _ => None,
        };
        if let (Some(seconds), Ok(number)) = (seconds, number.parse::<i64>()) {
            return Ok(now - number * seconds);
        }
    }
    let stamp = if text.len() == 10 {
        format!("{text}T00:00:00Z")
    } else {
        text.to_owned()
    };
    trailchart_protocol::parse_stamp(&stamp).ok_or_else(invalid)
}

/// How long one instant is after another: `0s`, `45m`, `2h10m`, `3d4h`.
pub fn span(from: i64, to: i64) -> String {
    let delta = to.saturating_sub(from).max(0);
    if delta < 60 {
        return format!("{delta}s");
    }
    if delta < 3_600 {
        return format!("{}m", delta / 60);
    }
    let (hours, minutes) = (delta / 3_600, (delta % 3_600) / 60);
    if hours < 24 {
        return if minutes == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h{minutes:02}m")
        };
    }
    format!("{}d{}h", delta / 86_400, (delta % 86_400) / 3_600)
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

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_000;

    #[test]
    fn since_understands_units_and_dates() {
        assert_eq!(since("30m", NOW).unwrap(), NOW - 1_800);
        assert_eq!(since("2h", NOW).unwrap(), NOW - 7_200);
        assert_eq!(since("7d", NOW).unwrap(), NOW - 604_800);
        // A bare date means midnight UTC, not "some time that day".
        assert_eq!(since("2023-11-14", NOW).unwrap(), 1_699_920_000);
        assert_eq!(since("2023-11-14T22:13:20Z", NOW).unwrap(), NOW);
        for bad in ["", "m", "soon", "2023-02-30", "10w"] {
            assert!(since(bad, NOW).is_err(), "{bad} should not parse");
        }
    }

    #[test]
    fn span_reads_like_a_duration() {
        assert_eq!(span(NOW, NOW), "0s");
        assert_eq!(span(NOW, NOW + 59), "59s");
        assert_eq!(span(NOW, NOW + 600), "10m");
        assert_eq!(span(NOW, NOW + 3_600), "1h");
        assert_eq!(span(NOW, NOW + 7_800), "2h10m");
        assert_eq!(span(NOW, NOW + 86_400 + 14_400), "1d4h");
        // Never negative: a clock that went backwards is not a negative stay.
        assert_eq!(span(NOW, NOW - 10), "0s");
    }
}
