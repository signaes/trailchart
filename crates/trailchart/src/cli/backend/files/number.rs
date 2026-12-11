//! The next card number, read off the directory itself.
//!
//! Numbers are never reused. A gap is a card that was removed or renamed, and
//! handing its number to new work would make two different cards share one
//! history in `git log --follow`. The highest number wins, even when the list
//! below it has holes.

use std::path::Path;

use crate::cli::error::CliError;

/// The next free `<slug>-NNNN`, as a number.
pub fn next(dir: &Path, slug: &str) -> Result<u32, CliError> {
    let cards = dir.join("cards");
    let prefix = format!("{slug}-");
    let mut highest = 0;
    let entries = match std::fs::read_dir(&cards) {
        Ok(entries) => entries,
        // A project with no `cards/` yet has none, which is not an error.
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(1),
        Err(err) => {
            return Err(CliError::Db(format!(
                "cannot read {}: {err}",
                cards.display()
            )));
        }
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(rest) = name.strip_suffix(".md") else {
            continue;
        };
        let Some(number) = rest.strip_prefix(&prefix) else {
            continue;
        };
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // A name longer than a u32 is not a number we could have written.
        if let Ok(number) = number.parse::<u32>() {
            highest = highest.max(number);
        }
    }
    highest
        .checked_add(1)
        .ok_or_else(|| CliError::Invalid(format!("{slug} has no number left above {highest}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir() -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("trailchart-number-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(dir.join("cards")).unwrap();
        dir
    }

    fn touch(dir: &Path, name: &str) {
        std::fs::write(dir.join("cards").join(name), "").unwrap();
    }

    #[test]
    fn an_empty_directory_starts_at_one() {
        assert_eq!(next(&temp_dir(), "demo").unwrap(), 1);
    }

    #[test]
    fn a_missing_cards_directory_starts_at_one() {
        let dir = temp_dir();
        std::fs::remove_dir(dir.join("cards")).unwrap();
        assert_eq!(next(&dir, "demo").unwrap(), 1);
    }

    #[test]
    fn the_highest_number_wins_and_gaps_are_not_filled() {
        let dir = temp_dir();
        touch(&dir, "demo-0001.md");
        touch(&dir, "demo-0007.md");
        assert_eq!(
            next(&dir, "demo").unwrap(),
            8,
            "a gap is a removed card, not a free slot"
        );
    }

    #[test]
    fn other_files_other_projects_and_junk_are_ignored() {
        let dir = temp_dir();
        touch(&dir, "demo-0002.md");
        touch(&dir, "demo-note.md");
        touch(&dir, "demo-.md");
        touch(&dir, "other-0099.md");
        touch(&dir, "demo-0009.txt");
        touch(&dir, ".lock");
        assert_eq!(next(&dir, "demo").unwrap(), 3);
    }
}
