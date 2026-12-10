//! The manifest of a project directory: `trailchart/<slug>/board.toml`.
//!
//! Small on purpose. It names the project and nothing else: paths, ids and state
//! all live in the card files, so there is exactly one place to look for each
//! fact and one place for a diff to appear.

use serde::{Deserialize, Serialize};
use trailchart_state::CardId;

use crate::card_doc::DocError;

/// The manifest a project directory carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardFile {
    /// Project slug. Must equal the directory name, and prefixes its card ids.
    pub slug: String,
    /// Human-facing name.
    pub title: String,
    /// What this project is for, when a title is not enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl BoardFile {
    /// Read a manifest.
    pub fn parse(text: &str) -> Result<Self, DocError> {
        toml::from_str(text).map_err(|e| DocError::Meta(e.to_string()))
    }

    /// Write a manifest, canonically.
    pub fn render(&self) -> Result<String, DocError> {
        toml::to_string(self).map_err(|e| DocError::Meta(e.to_string()))
    }

    /// Everything wrong with this manifest, given the directory it was found in.
    pub fn check(&self, directory: &str) -> Vec<String> {
        let mut problems = Vec::new();
        if CardId::parse(&self.slug).is_err() {
            problems.push(format!(
                "slug '{}' must be lowercase letters, digits or dashes",
                self.slug
            ));
        }
        if self.slug != directory {
            problems.push(format!(
                "slug is '{}' but the directory is '{directory}'; rename one of them",
                self.slug
            ));
        }
        if self.title.trim().is_empty() {
            problems.push("title is empty".to_owned());
        }
        problems
    }
}
