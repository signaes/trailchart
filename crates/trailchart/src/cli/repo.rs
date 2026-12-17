//! The board as a directory: `trailchart/<project>/board.toml` plus one file per
//! card under `cards/`.
//!
//! Discovery is deliberately dumb — `trailchart/*/board.toml`, one level, no
//! recursion — so a vendored tree can never contribute a project by accident.
//! Nothing here talks to a server: export and import do, and they live in the
//! command layer.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use crate::protocol::{BoardFile, CardDoc, CardView, format_stamp};
use crate::state::CardState;

/// The directory holding this repository's projects.
#[derive(Clone)]
pub struct Repo {
    root: PathBuf,
}

/// One project directory, loaded.
pub struct ProjectDir {
    /// `trailchart/<slug>/`
    pub dir: PathBuf,
    /// Its manifest.
    pub file: BoardFile,
    /// Every card file, in id order.
    pub cards: Vec<CardDoc>,
}

/// Why the directory could not be used.
#[derive(Debug)]
pub enum RepoError {
    /// No `trailchart/` directory at or above the given path.
    NotARepo(String),
    /// No such project.
    NoProject(String),
    /// A file could not be read or written.
    Io(String),
    /// A card or manifest did not parse.
    Doc(String),
}

impl fmt::Display for RepoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotARepo(path) => write!(
                f,
                "no trailchart/ directory at {path}: `tt --project <slug> new --title <text>` starts one, and --db/TT_DB reads a database instead"
            ),
            Self::NoProject(slug) => write!(f, "no project '{slug}' in this repository"),
            Self::Io(why) => write!(f, "{why}"),
            Self::Doc(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for RepoError {}

/// Where the board lives: `--dir`, else the nearest `trailchart/` at or above
/// the working directory.
pub fn locate(dir: Option<&Path>) -> Result<Repo, RepoError> {
    match dir {
        Some(path) => {
            let root = if path.ends_with("trailchart") {
                path.to_path_buf()
            } else {
                path.join("trailchart")
            };
            Ok(Repo { root })
        }
        None => {
            let here = std::env::current_dir().unwrap_or_default();
            match Repo::find(&here) {
                Ok(repo) => Ok(repo),
                // Nothing to find yet: `new` and `export` create the directory,
                // and the verbs that only read ask for it explicitly.
                Err(_) => Ok(Repo {
                    root: here.join("trailchart"),
                }),
            }
        }
    }
}

impl Repo {
    /// Find `trailchart/` at or above `start`.
    pub fn find(start: &Path) -> Result<Self, RepoError> {
        for dir in start.ancestors() {
            let candidate = dir.join("trailchart");
            if candidate.is_dir() {
                return Ok(Self { root: candidate });
            }
        }
        Err(RepoError::NotARepo(
            start.join("trailchart").display().to_string(),
        ))
    }

    /// The directory itself.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether the directory exists. `export` may create it; `check` may not.
    pub fn exists(&self) -> bool {
        self.root.is_dir()
    }

    /// Project slugs, in order.
    ///
    /// A directory that does not exist has no projects, and says why: the file
    /// backend is the default, so `tt status` in a tree with no `trailchart/`
    /// must name that instead of failing to read it.
    pub fn projects(&self) -> Result<Vec<String>, RepoError> {
        if !self.root.is_dir() {
            return Err(RepoError::NotARepo(self.root.display().to_string()));
        }
        let entries = fs::read_dir(&self.root)
            .map_err(|e| RepoError::Io(format!("cannot read {}: {e}", self.root.display())))?;
        let mut slugs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.join("board.toml").is_file()
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
            {
                slugs.push(name.to_owned());
            }
        }
        slugs.sort();
        Ok(slugs)
    }

    /// Load one project.
    pub fn load(&self, slug: &str) -> Result<ProjectDir, RepoError> {
        let dir = self.root.join(slug);
        let manifest = dir.join("board.toml");
        if !manifest.is_file() {
            return Err(RepoError::NoProject(slug.to_owned()));
        }
        let text = read(&manifest)?;
        let file =
            BoardFile::parse(&text).map_err(|e| RepoError::Doc(format!("{manifest:?}: {e}")))?;

        let mut cards = Vec::new();
        let cards_dir = dir.join("cards");
        if cards_dir.is_dir() {
            let mut paths: Vec<PathBuf> = fs::read_dir(&cards_dir)
                .map_err(|e| RepoError::Io(format!("cannot read {}: {e}", cards_dir.display())))?
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
                .collect();
            paths.sort();
            for path in paths {
                let text = read(&path)?;
                let card = CardDoc::parse(&text)
                    .map_err(|e| RepoError::Doc(format!("{}: {e}", path.display())))?;
                cards.push(card);
            }
        }
        Ok(ProjectDir { dir, file, cards })
    }

    /// Create a project directory, refusing to overwrite one that exists.
    pub fn create(&self, slug: &str, title: Option<&str>) -> Result<ProjectDir, RepoError> {
        let dir = self.root.join(slug);
        if dir.join("board.toml").is_file() {
            return Err(RepoError::Doc(format!("project '{slug}' already exists")));
        }
        fs::create_dir_all(dir.join("cards"))
            .map_err(|e| RepoError::Io(format!("cannot create {}: {e}", dir.display())))?;
        let file = BoardFile::new(slug, title.unwrap_or(slug));
        write(&dir.join("board.toml"), &file.render().map_err(doc)?)?;
        Ok(ProjectDir {
            dir,
            file,
            cards: Vec::new(),
        })
    }
}

impl ProjectDir {
    /// Where this card's file lives.
    pub fn card_path(&self, id: &str) -> PathBuf {
        self.dir.join("cards").join(format!("{id}.md"))
    }

    /// The next free `<slug>-NNNN` number.
    pub fn next_number(&self) -> u32 {
        let prefix = format!("{}-", self.file.slug);
        self.cards
            .iter()
            .filter_map(|card| card.meta.id.strip_prefix(&prefix))
            .filter_map(|rest| rest.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Write one card, creating `cards/` if needed.
    pub fn write_card(&self, card: &CardDoc) -> Result<(), RepoError> {
        let path = self.card_path(&card.meta.id);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| RepoError::Io(format!("cannot create {}: {e}", parent.display())))?;
        }
        write(&path, &card.render().map_err(doc)?)
    }

    /// Everything wrong with this project directory, as sentences.
    pub fn check(&self) -> Vec<String> {
        let directory = self
            .dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let mut problems: Vec<String> = self
            .file
            .check(&directory)
            .into_iter()
            .map(|problem| format!("board.toml: {problem}"))
            .collect();

        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for card in &self.cards {
            *seen.entry(card.meta.id.as_str()).or_default() += 1;
        }
        for (id, count) in &seen {
            if *count > 1 {
                problems.push(format!("'{id}' appears in {count} files"));
            }
        }

        for card in &self.cards {
            let where_ = format!("cards/{}.md", card.meta.id);
            for problem in card.check(&self.file.slug) {
                problems.push(format!("{where_}: {problem}"));
            }
            // A dependency in this project must exist here; one in another
            // project is somebody else's file to get right.
            let prefix = format!("{}-", self.file.slug);
            for dep in &card.meta.depends_on {
                if dep.starts_with(&prefix) && !seen.contains_key(dep.as_str()) {
                    problems.push(format!(
                        "{where_}: depends_on '{dep}' is not in this project"
                    ));
                }
            }
        }
        problems
    }
}

/// Copy what only the board knows into a card file: who holds it, how many
/// attempts it took, why it is blocked, and whether a human accepted it.
///
/// Title, body and dependencies are the file's own — they travel the other way,
/// through `push` — so `pull` never overwrites an edit. Returns whether the file
/// changed, which is what keeps a second `pull` from churning bytes.
pub fn absorb(doc: &mut CardDoc, view: &CardView) -> bool {
    let before = doc.meta.clone();
    if let Some(state) = CardState::parse(&view.state) {
        doc.meta.state = state;
    }
    doc.meta.owner = view.owner.clone();
    // A claim instant belongs to `in_progress` and to file mode. Whoever pulls
    // a card back to idle must not leave the old claim behind.
    doc.meta.claimed_at = match doc.meta.state {
        CardState::InProgress => doc.meta.claimed_at.clone(),
        _ => None,
    };
    doc.meta.attempts = view.attempts;
    doc.meta.blocked_on = view.blocked_on.clone();
    doc.meta.blocked_reason = view.blocked_reason.clone();
    doc.meta.verified_at = view.verified_at.map(format_stamp);
    doc.meta.reviewed_by = view.reviewed_by.clone();
    doc.meta.reviewed_at = view.reviewed_at.map(format_stamp);
    doc.meta.reviewed_version = view.reviewed_version;
    doc.meta.evidence = view.evidence.clone();
    doc.meta.clone() != before
}

fn read(path: &Path) -> Result<String, RepoError> {
    fs::read_to_string(path)
        .map_err(|e| RepoError::Io(format!("cannot read {}: {e}", path.display())))
}

fn write(path: &Path, contents: &str) -> Result<(), RepoError> {
    fs::write(path, contents)
        .map_err(|e| RepoError::Io(format!("cannot write {}: {e}", path.display())))
}

fn doc(err: impl fmt::Display) -> RepoError {
    RepoError::Doc(err.to_string())
}
