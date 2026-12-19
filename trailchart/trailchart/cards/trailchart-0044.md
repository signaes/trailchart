+++
id = "trailchart-0044"
title = "tt why and tt explain: lift the read script into verbs"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

Once scripts/why.sh has run on real history, the query belongs in `tt` where it inherits file and server modes, the help surface and the manual guard.

- `tt why <path>[:line]` and `tt explain <rev>`: the resolution and the printed record are the script's, unchanged.
- Documented in manual.md; the help test covers both names; no new dependency.
- Blocked on trailchart-0042.

## Done evidence

check.sh 0, e2e 0. tt why <path>[:line] and tt explain <rev> in cli/why.rs, answered before a backend opens: git blame / rev-parse, Trailers::parse shared with the hook, CardDoc for the record. Prints id (state), title, commit, and only the ## Decisions / ## Done evidence sections verbatim. Tests: split_target and why_sections unit tables plus tests/why.rs over real git (why/explain output, untrailered exits 0, ghost card, bad rev, missing path exit 3). Live: tt explain 04cbf69 -> trailchart-0037; tt why scripts/why.sh:3 -> trailchart-0042; tt explain 70c18da -> no Card: trailer. manual.md and AGENTS.md updated.
