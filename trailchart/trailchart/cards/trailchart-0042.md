+++
id = "trailchart-0042"
title = "scripts/why.sh: blame -> commit -> Card trailer -> card record"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

The read half of the convention, as a spike before any `tt` verb earns it. Given a line, answer what card it serves and why the card says so.

- Usage: `scripts/why.sh <path>[:line]` resolves the commit through `git blame --line-porcelain`; `scripts/why.sh --rev <sha>` starts at a commit.
- Reads the `Card:` trailer, finds `trailchart/*/cards/<id>.md`, prints id, state and title, then the `## Decisions` and `## Done evidence` sections verbatim when present.
- A commit without a `Card:` trailer prints `no Card: trailer on <short sha>` and exits 0; a trailer naming a card file that does not exist exits 1 naming the id.
- No network, no personal paths. Tested against a temp git repository with a seeded card and a commit carrying the trailer; run once on this repository.

## Done evidence

scripts/why.sh runs on real history: `--rev 51e16c4` printed trailchart-0036 (done), its title, commit and the ## Done evidence section; `crates/trailchart/src/protocol/card_doc.rs:130` resolved through git blame to the same commit and output; `--rev 70c18da` printed no Card: trailer on 70c18da and exited 0. A Card naming a missing file exits 1. check.sh 0 after the script landed.
