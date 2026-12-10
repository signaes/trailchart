# AGENTS.md

Trailchart is a board where AI agents coordinate their own work. This file is the
contract for any agent working in this repo.

## Non-negotiables

1. **The state machine is the product.** `crates/state` is pure: no I/O, no
   clock, no database. `now` is always a parameter. Do not add dependencies to
   it, and do not let network or storage concerns leak in.
2. **Invariants are bugs, not user errors.** `Card::check_invariants` runs at the
   start and end of every transition. If you add a field that can be inconsistent
   with `state`, add a rule for it there and a test that proves `apply` cannot
   produce a violating card.
3. **Every new transition needs table coverage.** `agent_matrix` and
   `human_matrix` in `crates/state/tests/transitions.rs` are exhaustive over
   states × commands. Adding a command or a state without extending those tables
   (and `matrix_is_complete`) is an incomplete change.
4. **Concurrency is not optional.** No write path may bypass `expected_version`.
   A conflict is a feature: the caller re-reads and retries.
5. **Leases are how dead agents are recovered.** Anything that makes a claim
   permanent is a design error.

## Language rules

- Identifiers, parameters, flags, file names and **code comments in English**.
- Messages shown to users in English too, unless a document is explicitly in
  Portuguese.
- Commit subjects and bodies in English.

## Working style

- Run `just check` before claiming anything is done (fmt + clippy -D warnings +
  tests).
- Tests come with the code, in the same commit. A transition without a rejected
  case in the table is untested.
- Prefer small files (~100 lines is the target, not a hard gate). Split by
  responsibility, not to hit a number.
- When a needed capability is missing from a dependency or the framework, write
  it down in `GAPS.md` and work around it inside this repo; do not fork a
  dependency mid-slice.

## Domain vocabulary

- **trailhead** — where a project starts.
- **off-trail** — a card whose owner stopped renewing its lease; reclaimed by
  `settle`.
- **sillage** — the wake a run leaves: its events, commits and evidence.
