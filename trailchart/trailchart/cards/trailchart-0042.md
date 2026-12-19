+++
id = "trailchart-0042"
title = "scripts/why.sh: blame -> commit -> Card trailer -> card record"
state = "idle"
created = "2026-12-19T10:11:22Z"
+++

The read half of the convention, as a spike before any `tt` verb earns it. Given a line, answer what card it serves and why the card says so.

- Usage: `scripts/why.sh <path>[:line]` resolves the commit through `git blame --line-porcelain`; `scripts/why.sh --rev <sha>` starts at a commit.
- Reads the `Card:` trailer, finds `trailchart/*/cards/<id>.md`, prints id, state and title, then the `## Decisions` and `## Done evidence` sections verbatim when present.
- A commit without a `Card:` trailer prints `no Card: trailer on <short sha>` and exits 0; a trailer naming a card file that does not exist exits 1 naming the id.
- No network, no personal paths. Tested against a temp git repository with a seeded card and a commit carrying the trailer; run once on this repository.
