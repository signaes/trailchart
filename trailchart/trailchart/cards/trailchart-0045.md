+++
id = "trailchart-0045"
title = "Backfill commit-to-card links for work landed before the convention"
state = "blocked"
blocked_on = "dependency"
blocked_reason = "waits for the Card trailer rule to be the reference"
depends_on = ["trailchart-0037"]
created = "2026-12-19T10:11:22Z"
+++

Commits landed before the trailer convention mention cards in prose (15 of the last 50 name an id; none carry a trailer). A one-shot script lists those commits, extracts the ids, and reports the ones with no card at all - the output becomes a reviewable diff, never a history rewrite (GEN-12: history is append-only).

- Reads `git log` for a chosen range and prints, per commit: sha, extracted card ids, matched card file or "none".
- For matched commits, `--write` appends the commit's prose into the card's `## Decisions` section only when the card has none, as a separate commit the human reads.
- Blocked on trailchart-0037 (the trailer rule is the reference).
