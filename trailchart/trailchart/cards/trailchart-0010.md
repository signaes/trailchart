+++
id = "trailchart-0010"
title = "Phase 2: files become the source when no source is chosen"
state = "idle"
created = "2026-12-11T00:06:07Z"
+++

The flip, and only the flip. With neither --db nor TT_SERVER, tt uses the file backend implemented in trailchart-0008; --source db keeps the old behaviour explicit, and TT_SOURCE overrides both. Precedence must be defined rather than accidental (today: files win when --source files). Then decide what the retired verbs mean: export and import disappear in file mode (a repository already is the board), pull and push become no-ops or move only the derived facts, and check stays. settle, renew and events keep refusing in one sentence, and a stale claim needs an explicit act — tt take --reclaim or a documented force-release — because nothing expires without a clock. Proof: the same state x verb table run against the default source, a migration test that this repository's own board (trailchart/trailchart/) reads identically after the flip, and an e2e whose every existing block passes with no TT_DB set. Do not touch util::default_db_path in this card.

## Decisions

From 83f8688 (feat(cli): the repository is the board by default (trailchart-0010)):

With no `--db` and no `--server`, `tt` now reads and writes
`trailchart/<project>/cards/`. The database becomes the opt-in coordination mode,
which is the whole point: install nothing, commit a directory.
The source is CHOSEN, never inferred. `--source files|db` and `TT_SOURCE` decide;
with nothing explicit the order is `--server`, `--db`, then the files. A
`trailchart/` directory is never sniffed for, so a checkout with `TT_DB` set keeps
using that database. An explicit source that contradicts a flag is exit 1 naming
both — never a silent winner, because the silent winner is how a board loses
claims.
What the mode cannot do, it says: `export` and `import` refuse and point at `new`
and `check`; `pull` and `push` are no-ops that say the files are the board (still
validating the repository and still emitting the same zero counters in `--json`, so
a script ending every edit with `tt push` keeps working and never claims to have
sent anything); `renew`, `settle`, `events`, `init` and the token verbs refuse in
messages that name the mode and the way out. `tt take --reclaim <age> [--reason]`
is the explicit act for a stale claim — nothing expires on its own without a clock,
and a card held without `claimed_at` cannot be proved stale, so it is left alone.
The reason is not persisted: a card file has no event log, so it belongs in the
commit.
Proof in three shapes: the state x verb table run through the real binary with no
flags and no TT_* at all, byte-identical to `--source files` and agreeing with
`trailchart_state::apply` (the one cell a file cannot honour, `renew`, must refuse
exactly twice, so a translation bug cannot hide); this repository's own board
reading byte-identical with and without the flag; and e2e green with `TT_DB` unset
everywhere plus a bare-repository block under `env -i`. Guard bitten: letting
`--source files` silently win over `--db` failed the contradiction test.
155 tests (was 148), gate green, e2e ok — re-run by the parent.
