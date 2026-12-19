+++
id = "trailchart-0045"
title = "Backfill commit-to-card links for work landed before the convention"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

Commits landed before the trailer convention mention cards in prose (15 of the last 50 name an id; none carry a trailer). A one-shot script lists those commits, extracts the ids, and reports the ones with no card at all - the output becomes a reviewable diff, never a history rewrite (GEN-12: history is append-only).

- Reads `git log` for a chosen range and prints, per commit: sha, extracted card ids, matched card file or "none".
- For matched commits, `--write` appends the commit's prose into the card's `## Decisions` section only when the card has none, as a separate commit the human reads.
- Blocked on trailchart-0037 (the trailer rule is the reference).

## Done evidence

check.sh 0, e2e 0. scripts/backfill-cards.sh walks git rev-list (whole history by default, --range optional), skips commits carrying a Card: trailer, extracts full ids and "Cards NNNN" numbers (one-project prefix), matches against that commit tree. Real run: 19 matched, 1 named a missing card file, 72 named no card, 5 already carried a trailer. --write appended prose into 19 cards ## Decisions (none had one); tt check ok: 45 cards; a second --write in a scratch fixture is a no-op.
