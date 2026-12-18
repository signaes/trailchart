//! `tt man`: the contract, shipped inside the binary.
//!
//! An agent may hold nothing but the executable — no repository, no README, no
//! network. The manual is compiled in, so it cannot describe a different build
//! than the one printing it, and reading it opens no database.

use crate::cli::error::CliError;

/// The manual. Compiled in, not read at run time.
const MANUAL: &str = include_str!("manual.md");

/// One section per `## slug`, in file order. The heading stays in the text so a
/// single section still reads as markdown.
fn sections() -> Vec<(&'static str, &'static str)> {
    let cuts: Vec<(usize, &'static str)> = MANUAL
        .match_indices("\n## ")
        .map(|(index, _)| {
            let rest = &MANUAL[index + "\n## ".len()..];
            let slug = rest.split_whitespace().next().unwrap_or("");
            (index, slug)
        })
        .collect();
    let mut out = Vec::new();
    for (position, (index, slug)) in cuts.iter().enumerate() {
        let end = cuts
            .get(position + 1)
            .map_or(MANUAL.len(), |(next, _)| *next);
        out.push((*slug, MANUAL[index + 1..end].trim_end()));
    }
    out
}

/// The whole manual, or one section.
pub fn render(section: Option<&str>) -> Result<String, CliError> {
    let sections = sections();
    let Some(wanted) = section else {
        return Ok(format!("{}\n", MANUAL.trim_end()));
    };
    let needle = wanted.trim().to_ascii_lowercase();
    if let Some((_, text)) = sections
        .iter()
        .find(|(slug, _)| slug.eq_ignore_ascii_case(&needle))
    {
        return Ok(format!("{text}\n"));
    }
    let names: Vec<&str> = sections.iter().map(|(slug, _)| *slug).collect();
    Err(CliError::Invalid(format!(
        "no section '{wanted}'; try one of: {}",
        names.join(", ")
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_has_its_sections() {
        let names: Vec<&str> = sections().into_iter().map(|(slug, _)| slug).collect();
        assert_eq!(
            names,
            [
                "lifecycle",
                "verbs",
                "states",
                "errors",
                "log",
                "files",
                "tokens",
                "rules",
                "accept",
                "audit"
            ]
        );
    }

    #[test]
    fn one_section_can_be_asked_for() {
        let errors = render(Some("errors")).expect("a section");
        assert!(errors.starts_with("## errors"));
        assert!(errors.contains("| 2 |"));
        assert!(!errors.contains("## verbs"));
    }

    #[test]
    fn an_unknown_section_names_the_real_ones() {
        let error = render(Some("nope")).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("lifecycle"), "{message}");
        assert!(message.contains("errors"), "{message}");
    }

    /// The guard that keeps this honest: a verb the CLI grows but the manual does
    /// not describe fails the build, instead of being discovered by an agent.
    #[test]
    fn every_subcommand_is_in_the_manual() {
        use clap::CommandFactory;
        let command = crate::cli::args::Cli::command();
        for sub in command.get_subcommands() {
            let name = sub.get_name();
            assert!(
                MANUAL.contains(&format!("tt {name}")) || MANUAL.contains(name),
                "'{name}' has no line in crates/trailchart/src/cli/manual.md"
            );
        }
    }

    /// Same rule for the exit contract: a code an agent cannot look up is a code
    /// it cannot branch on.
    #[test]
    fn every_exit_code_is_in_the_manual() {
        for code in 0..=7 {
            assert!(
                MANUAL.contains(&format!("| {code} |")),
                "exit code {code} is not in the manual"
            );
        }
    }
}
