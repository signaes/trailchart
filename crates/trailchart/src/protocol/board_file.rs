//! The manifest of a project directory: `trailchart/<slug>/board.toml`.
//!
//! Small on purpose. It names the project, the file format it is written in, and
//! nothing else: paths, ids and state all live in the card files, so there is
//! exactly one place to look for each fact and one place for a diff to appear.
//!
//! The `version` key is what makes the format someone else's data rather than an
//! implementation detail. It is the *file* format version, not the crate's, and a
//! build refuses a manifest it does not understand instead of guessing.

use crate::state::CardId;
use serde::{Deserialize, Serialize};

use crate::protocol::card_doc::DocError;

/// The `board.toml` format this build writes and understands.
pub const FORMAT_VERSION: u32 = 1;

/// The manifest a project directory carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardFile {
    /// The file format version. First key on disk, so a reader meets it first.
    pub version: u32,
    /// Project slug. Must equal the directory name, and prefixes its card ids.
    pub slug: String,
    /// Human-facing name.
    pub title: String,
    /// What this project is for, when a title is not enough.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A manifest as it might arrive: the version may be absent, which `BoardFile`
/// itself never is once it has been accepted.
#[derive(Deserialize)]
struct RawBoardFile {
    version: Option<u32>,
    slug: String,
    title: String,
    #[serde(default)]
    description: Option<String>,
}

impl BoardFile {
    /// A manifest for a project that does not have one yet.
    pub fn new(slug: &str, title: &str) -> Self {
        Self {
            version: FORMAT_VERSION,
            slug: slug.to_owned(),
            title: title.to_owned(),
            description: None,
        }
    }

    /// Read a manifest, refusing one this build cannot read.
    ///
    /// A missing version is not "version 1 by default": an unversioned file was
    /// written by something that did not say what it wrote, and the whole point
    /// of the key is that the answer is in the file.
    pub fn parse(text: &str) -> Result<Self, DocError> {
        let raw: RawBoardFile = toml::from_str(text).map_err(|e| DocError::Meta(e.to_string()))?;
        match raw.version {
            Some(FORMAT_VERSION) => Ok(Self {
                version: FORMAT_VERSION,
                slug: raw.slug,
                title: raw.title,
                description: raw.description,
            }),
            Some(other) => Err(DocError::Meta(format!(
                "board.toml is file format version {other}; this build understands version {FORMAT_VERSION} — upgrade tt, or rewrite the manifest"
            ))),
            None => Err(DocError::Meta(format!(
                "board.toml has no version; this build understands file format version {FORMAT_VERSION} — add `version = {FORMAT_VERSION}` as the first line"
            ))),
        }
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
