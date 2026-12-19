//! The commit-message trailer block: `Card:` and `Why-not:`.
//!
//! The message is where the link from code to card is stored, because git
//! already knows how to read a trailer (`%(trailers:key=Card)`), it survives a
//! rebase, and every forge renders it. Nothing here touches the filesystem: the
//! caller answers whether an id names a card.

/// The message git prints when a commit names no card at all.
const NO_CARD: &str = "no `Card:` trailer: add `Card: <id>` naming the card this commit serves, or `Card: none` with a `Why-not: <one line>`; amend with `git commit --amend` and put it in the last paragraph";

/// What the trailer block of a commit message says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Trailers {
    /// Every `Card:` value, in the order written.
    pub(crate) cards: Vec<String>,
    /// The `Why-not:` line, when one was written.
    pub(crate) why_not: Option<String>,
}

impl Trailers {
    /// Read the last paragraph of the message, the only place git looks.
    pub(crate) fn parse(message: &str) -> Self {
        let mut parsed = Self::default();
        for line in trailer_block(message) {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "card" => parsed.cards.push(value.to_owned()),
                "why-not" if parsed.why_not.is_none() => parsed.why_not = Some(value.to_owned()),
                _ => {}
            }
        }
        parsed
    }

    /// Whether `Card: none` was written.
    fn none_marker(&self) -> bool {
        self.cards
            .iter()
            .any(|value| value.eq_ignore_ascii_case("none"))
    }

    /// Every `Card:` value that is meant as a card id, empty ones included so a
    /// bare `Card:` is reported rather than ignored.
    fn ids(&self) -> Vec<&str> {
        self.cards
            .iter()
            .map(String::as_str)
            .filter(|value| !value.eq_ignore_ascii_case("none"))
            .collect()
    }
}

/// Every problem with the trailer block, in one pass, one sentence each.
///
/// `known` answers whether an id names a card file in this repository.
pub(crate) fn problems(trailers: &Trailers, known: &dyn Fn(&str) -> bool) -> Vec<String> {
    if trailers.cards.is_empty() {
        return vec![NO_CARD.to_owned()];
    }
    let mut found = Vec::new();
    let none = trailers.none_marker();
    let ids = trailers.ids();
    let empty = ids.iter().filter(|id| id.is_empty()).count();
    if empty > 0 {
        found.push(
            "`Card:` is empty: name a card id, or write `Card: none` with `Why-not: <one line>`"
                .to_owned(),
        );
    }
    let named: Vec<&str> = ids.iter().copied().filter(|id| !id.is_empty()).collect();
    if none && !named.is_empty() {
        found.push(format!(
            "`Card: none` cannot sit beside a card id ({}) - keep one or the other",
            named.join(", ")
        ));
    }
    if none && !why_not_given(trailers) {
        found.push(
            "`Card: none` needs a `Why-not: <one line>` saying why no card applies".to_owned(),
        );
    }
    for id in &named {
        if !known(id) {
            found.push(format!(
                "`Card: {id}` names no card file here (expected trailchart/<project>/cards/{id}.md); `tt list` shows what exists"
            ));
        }
    }
    found
}

fn why_not_given(trailers: &Trailers) -> bool {
    trailers
        .why_not
        .as_deref()
        .is_some_and(|line| !line.trim().is_empty())
}

/// The paragraph git reads as trailers: after the last blank line, trailing
/// blank lines ignored. Continuation lines (leading whitespace) are not keys.
fn trailer_block(message: &str) -> Vec<&str> {
    let lines: Vec<&str> = message.lines().collect();
    let end = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    let start = lines[..end]
        .iter()
        .rposition(|line| line.trim().is_empty())
        .map_or(0, |blank| blank + 1);
    lines[start..end]
        .iter()
        .copied()
        .filter(|line| !line.starts_with(char::is_whitespace))
        .collect()
}

/// The project slug a card id names: `<slug>-<digits>`, the slug keeping any
/// dashes of its own.
pub(crate) fn project_of(id: &str) -> Option<&str> {
    let (slug, number) = id.rsplit_once('-')?;
    let numbered =
        !slug.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    numbered.then_some(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(message: &str) -> Trailers {
        Trailers::parse(message)
    }

    #[test]
    fn the_trailer_block_is_the_last_paragraph_only() {
        let message =
            "Card: demo-0001\n\nsubject line\n\nbody prose\n\nCard: demo-0002\nAgent: hermes\n";
        assert_eq!(parsed(message).cards, ["demo-0002"]);
        assert_eq!(
            parsed("Card: demo-0001\n\nsubject\n\nbody with no trailer"),
            Trailers::default()
        );
        assert_eq!(parsed(""), Trailers::default());
    }

    #[test]
    fn keys_are_case_insensitive_repeat_and_ignore_continuations() {
        let message = "subject\n\ncard: demo-0001\nCARD: demo-0002\n  Card: demo-0009\nwhy-not: the board is elsewhere\n";
        let trailers = parsed(message);
        assert_eq!(trailers.cards, ["demo-0001", "demo-0002"]);
        assert_eq!(trailers.why_not.as_deref(), Some("the board is elsewhere"));
    }

    #[test]
    fn project_of_splits_at_the_last_dash_before_digits() {
        assert_eq!(project_of("trailchart-0037"), Some("trailchart"));
        assert_eq!(project_of("a-b-0012"), Some("a-b"));
        assert_eq!(project_of("demo-1"), Some("demo"));
        for bad in ["demo", "demo-", "-0001", "demo-x1", "demo-12a", ""] {
            assert_eq!(project_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_problem_table_covers_every_shape_of_trailer_block() {
        let known = |id: &str| matches!(id, "demo-0001" | "trailchart-0037");
        let cases: [(&str, &[&str]); 8] = [
            ("subject\n\nbody", &["no `Card:` trailer"]),
            ("subject\n\nCard: demo-0001", &[]),
            ("subject\n\nCard: demo-0001\nCard: trailchart-0037", &[]),
            (
                "subject\n\nCard: demo-0404",
                &["`Card: demo-0404` names no card file"],
            ),
            (
                "subject\n\nCard: demo-0001\nCard: demo-0404",
                &["`Card: demo-0404` names no card file"],
            ),
            (
                "subject\n\nCard: none\nWhy-not: the board is elsewhere",
                &[],
            ),
            ("subject\n\nCard: none", &["needs a `Why-not: <one line>`"]),
            (
                "subject\n\nCard: none\nCard: demo-0001\nWhy-not: both",
                &["cannot sit beside a card id (demo-0001)"],
            ),
        ];
        for (message, expected) in cases {
            let found = problems(&parsed(message), &known);
            assert_eq!(found.len(), expected.len(), "{message:?} gave {found:?}");
            for (needle, problem) in expected.iter().zip(&found) {
                assert!(problem.contains(needle), "{needle:?} not in {problem:?}");
            }
        }
    }

    #[test]
    fn an_empty_card_value_and_a_missing_why_not_are_reported_together() {
        let found = problems(&parsed("subject\n\nCard: none\nWhy-not:  "), &|_| true);
        assert_eq!(found.len(), 1, "{found:?}");
        let found = problems(&parsed("subject\n\nCard:"), &|_| true);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("`Card:` is empty"));
    }
}
