//! The versioned card: TOML front matter, markdown prose.
//!
//! A card in a repository is read by people and reviewed in diffs, so the facts
//! are typed TOML and the prose stays markdown — the body needs no escaping, and
//! a one-line edit is a one-line diff. `render` is canonical: same content, same
//! bytes, so a write that changes nothing produces no diff at all.
//!
//! ```text
//! +++
//! id = "demo-0007"
//! title = "Fold the 404 message into the protocol crate"
//! state = "idle"
//! created = "2026-12-10T11:00:00Z"
//! +++
//!
//! The remote backend prints the message twice.
//! ```

use std::fmt;

use crate::state::{CardId, CardState};
use serde::{Deserialize, Serialize};

use crate::protocol::stamp;

/// The opening fence; a card file starts with it, on its own line.
const OPEN: &str = "+++\n";
/// The closing fence, as a full line of its own.
const CLOSE: &str = "\n+++\n";

/// The facts a card file carries.
///
/// Field order is the order they appear in the file, so the output is stable
/// across runs and machines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardMeta {
    /// Card id, e.g. `demo-0007`. Its prefix is the project.
    pub id: String,
    /// Short summary.
    pub title: String,
    /// What the repository says about the work: `idle` means "ready".
    #[serde(with = "crate::protocol::wire::card_state")]
    pub state: CardState,
    /// Who holds it, as of the last `tt pull`. Never edited by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// When the current claim began, `YYYY-MM-DDTHH:MM:SSZ`; only while
    /// `in_progress`. A file has no lease, so this is how a stale claim stays
    /// visible instead of disappearing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claimed_at: Option<String>,
    /// Claims so far, as of the last `tt pull`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub attempts: u32,
    /// `human`, `dependency` or `self_pause`, when blocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_on: Option<String>,
    /// Why it is blocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
    /// Cards that must finish first, in this project's namespace.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// When a human accepted it, as of the last `tt pull`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<String>,
    /// Agent that reviewed the finished work; a review is an annotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_by: Option<String>,
    /// When the review was recorded, `YYYY-MM-DDTHH:MM:SSZ`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<String>,
    /// Card version the reviewer read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_version: Option<u64>,
    /// What the reviewer ran, read and did not check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// Creation time, `YYYY-MM-DDTHH:MM:SSZ`.
    pub created: String,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// A card file: its facts and its prose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDoc {
    /// The front matter.
    pub meta: CardMeta,
    /// The markdown body, without the surrounding blank lines.
    pub body: String,
}

impl CardDoc {
    /// Read a card file.
    pub fn parse(text: &str) -> Result<Self, DocError> {
        let rest = text.strip_prefix(OPEN).ok_or(DocError::NoFrontMatter)?;
        let (meta, body) = rest
            .split_once(CLOSE)
            .ok_or(DocError::UnclosedFrontMatter)?;
        let meta: CardMeta = toml::from_str(meta).map_err(|e| DocError::Meta(e.to_string()))?;
        Ok(Self {
            meta,
            body: body.trim_start_matches('\n').trim_end().to_owned(),
        })
    }

    /// Write a card file, canonically: one trailing newline, no blank lines
    /// between the fence and the prose beyond a single separator.
    pub fn render(&self) -> Result<String, DocError> {
        let meta = toml::to_string(&self.meta).map_err(|e| DocError::Meta(e.to_string()))?;
        let body = self.body.trim_end();
        if body.is_empty() {
            return Ok(format!("{OPEN}{meta}+++\n"));
        }
        Ok(format!("{OPEN}{meta}+++\n\n{body}\n"))
    }

    /// Append the close evidence as a `## Done evidence` section, unless the
    /// body already carries one. Returns whether the body changed.
    ///
    /// A file keeps no event log, so the reason `tt done --reason` carried is
    /// the only record of the work; without this step it is dropped on the
    /// floor the moment the command returns.
    pub fn record_done_evidence(&mut self, reason: &str) -> bool {
        let reason = reason.trim();
        if reason.is_empty() || self.has_heading("## Done evidence") {
            return false;
        }
        let body = self.body.trim_end();
        self.body = if body.is_empty() {
            format!("## Done evidence\n\n{reason}")
        } else {
            format!("{body}\n\n## Done evidence\n\n{reason}")
        };
        true
    }

    /// Whether a line of the body is `heading`, or starts with it followed by a
    /// separator (`## Done evidence - hermes` is the same section).
    fn has_heading(&self, heading: &str) -> bool {
        self.body.lines().any(|line| {
            line.trim()
                .strip_prefix(heading)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '-', '\u{2014}']))
        })
    }

    /// Everything wrong with this file, as sentences a person can act on.
    ///
    /// `project` is the directory the file was found in; an empty result means
    /// the file agrees with itself and with where it lives.
    pub fn check(&self, project: &str) -> Vec<String> {
        let mut problems = Vec::new();
        let meta = &self.meta;

        if CardId::parse(&meta.id).is_err() {
            problems.push(format!("id '{}' is not a card id", meta.id));
        }
        let prefix = format!("{project}-");
        if !meta.id.starts_with(&prefix) {
            problems.push(format!(
                "id '{}' does not belong here: cards in 'trailchart/{project}/' start with '{prefix}'",
                meta.id
            ));
        }
        if meta.title.trim().is_empty() {
            problems.push("title is empty".to_owned());
        }
        if meta.state == CardState::Blocked {
            if meta.blocked_on.as_deref().unwrap_or("").trim().is_empty() {
                problems.push("state is blocked but blocked_on is empty".to_owned());
            }
            if meta
                .blocked_reason
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
            {
                problems.push("state is blocked but blocked_reason is empty".to_owned());
            }
        }
        if meta.state == CardState::Blocked
            && meta.blocked_on.as_deref() == Some("dependency")
            && meta.depends_on.is_empty()
        {
            problems.push("blocked on a dependency but depends_on names no card".to_owned());
        }
        if meta.claimed_at.is_some() && meta.state != CardState::InProgress {
            problems.push("claimed_at is set but the card is not in_progress".to_owned());
        }
        if meta.verified_at.is_some() && meta.state != CardState::Done {
            problems.push("verified_at is set but the card is not done".to_owned());
        }
        let review_fields = [
            meta.reviewed_by.is_some(),
            meta.reviewed_at.is_some(),
            meta.reviewed_version.is_some(),
            meta.evidence.is_some(),
        ];
        if review_fields.iter().any(|set| *set) && meta.state != CardState::Done {
            problems.push("review fields are set but the card is not done".to_owned());
        }
        if review_fields.iter().any(|set| *set) && !review_fields.iter().all(|set| *set) {
            problems.push(
                "a review needs reviewed_by, reviewed_at, reviewed_version and evidence".to_owned(),
            );
        }
        // Acceptance is a later fact than creation: a file where it is not is a
        // merge artefact or a hand edit, and either way the two instants
        // contradict each other. Unparseable instants are reported below, once,
        // rather than twice.
        if let Some(verified) = meta.verified_at.as_deref()
            && let (Some(verified_at), Some(created_at)) =
                (stamp::parse(verified), stamp::parse(&meta.created))
            && verified_at < created_at
        {
            problems.push(format!(
                "verified_at '{verified}' predates created '{}': acceptance cannot come before the card exists",
                meta.created
            ));
        }
        for when in [
            Some(&meta.created),
            meta.claimed_at.as_ref(),
            meta.verified_at.as_ref(),
            meta.reviewed_at.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            if stamp::parse(when).is_none() {
                problems.push(format!("'{when}' is not a YYYY-MM-DDTHH:MM:SSZ timestamp"));
            }
        }
        for dep in &meta.depends_on {
            if CardId::parse(dep).is_err() {
                problems.push(format!("depends_on entry '{dep}' is not a card id"));
            }
        }
        problems
    }
}

/// Why a card file could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocError {
    /// The file does not start with a `+++` line.
    NoFrontMatter,
    /// A `+++` opener with no closer.
    UnclosedFrontMatter,
    /// The front matter is not TOML, or not these fields.
    Meta(String),
}

impl fmt::Display for DocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFrontMatter => f.write_str(
                "no front matter: a card file starts with a '+++' line (and must use LF, not CRLF)",
            ),
            Self::UnclosedFrontMatter => {
                f.write_str("the '+++' front matter is never closed by another '+++' line")
            }
            Self::Meta(why) => write!(f, "front matter is not valid: {why}"),
        }
    }
}

impl std::error::Error for DocError {}
