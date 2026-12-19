+++
id = "trailchart-0012"
title = "One crate with modules, until something outside needs a piece"
state = "idle"
created = "2026-12-11T01:17:33Z"
+++

DECISION: collapse the five workspace crates (state, protocol, store, cli, server) into one crate named trailchart with one module per layer, and publish once. Why: five crates means five names and five versions on crates.io for a tool people install as two binaries, and the publish order (state, protocol, store, cli, server) is a permanent tax on every release. The layering is already enforced by scripts/check-boundary.sh, not by Cargo, so the boundary survives the merge as a module rule: state knows nothing in the crate, protocol may use state, store may use both, cli and server are siblings that may use store and must never use each other. That script has to be rewritten first, because cargo tree stops answering the question once there is one crate: grep the use crate:: lines per module instead, and keep the same failure modes. What moves: every crate:: import becomes crate::module::, integration tests that said trailchart_state:: say trailchart::state::, include_str paths for manual.md and manual assets, the two bins, and the [lib] surface, which becomes internal (nothing outside will link it). Not in scope: changing behaviour, the file format, or the test suite's shape - this is a move, and the 163 tests are the proof it was only a move. Rule for the future: a layer is extracted into a crate only when something outside this repository needs it, which is never true today.

## Decisions

From afee6e6 (refactor(crate): one crate, one module per layer (trailchart-0012)):

The five workspace crates had to be published as five names, five versions, in
dependency order, for a tool people install as two binaries. The layering was never
enforced by Cargo anyway — check-boundary.sh enforced it — so it survives as a
module rule.
`crates/trailchart` now holds `src/{state,protocol,store,cli,server}`, one `lib` and
the three bins with unchanged names, so `deploy/` and the installed binaries are
untouched. Imports moved mechanically; the library surface is internal, which is a
simplification: nothing outside will ever link it.
The boundary script was rewritten FIRST, before anything moved, because `cargo tree`
stops answering once there is one crate: it now greps each module's `use crate::`
lines, plus the two dependency-only rules as text checks (`cli` must not mention
`axum::`, `server` must not mention `reqwest::`). Bitten: one forbidden import per
module made all seven rules fire, then the files were restored byte-for-byte.
`store/store.rs` became `store/db.rs` — clippy's `module_inception`, and a better
name for the file that opens the database.
163 tests before, 163 after (three `tokens.rs` merged with prefixes instead of
colliding), gate green, e2e ok — re-run by the parent.
