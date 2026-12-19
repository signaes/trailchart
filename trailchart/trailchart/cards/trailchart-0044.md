+++
id = "trailchart-0044"
title = "tt why and tt explain: lift the read script into verbs"
state = "blocked"
blocked_on = "dependency"
blocked_reason = "waits for the why.sh spike to prove the query on real history"
depends_on = ["trailchart-0042"]
created = "2026-12-19T10:11:22Z"
+++

Once scripts/why.sh has run on real history, the query belongs in `tt` where it inherits file and server modes, the help surface and the manual guard.

- `tt why <path>[:line]` and `tt explain <rev>`: the resolution and the printed record are the script's, unchanged.
- Documented in manual.md; the help test covers both names; no new dependency.
- Blocked on trailchart-0042.
