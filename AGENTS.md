# AGENTS.md

Trailchart is a board where AI agents coordinate their own work. This file is the
contract for any agent working in this repo.

<!-- principles:begin general -->
## Principles: general

- **GEN-01 Model meaning in types.** Use a type per concept: a newtype for an
  identifier, an enum where a boolean cannot say the third state, a validating
  constructor, never a pile of primitives that can stand for one another
  (GEN-15). Why: Types are the only documentation a compiler enforces.
- **GEN-02 Errors are values.** Return a result, add context as it propagates,
  and never panic or throw on a path that can fail on input. Validate at the
  boundary; inside the domain, make illegal states unrepresentable. Why: An
  error without context costs the next reader a debugging session.
- **GEN-03 Serialization at the edges.** Parse external input into explicit wire
  types and convert them into domain types; domain types carry no format
  attributes and no framework names. Absent data stays absent, never a zero or
  an empty string that looks like a value.
- **GEN-04 Ordered output is explicit.** Same input, byte-identical output: no
  hash-map iteration where order reaches the output, no timestamps, no
  environment lookups mid-computation. Every ordering states its tiebreaker, and
  the clock is read once at the edge and passed in.
- **GEN-05 A versioned format never downgrades.** When input carries the current
  version's marker, a parse failure is an error; fall back to an older format
  only for input that has no marker at all. Round-trip (`parse(emit(x))`) is the
  contract, and a missing required field fails by name.
- **GEN-06 Report every problem.** Validation collects all findings in one pass,
  in stable order, and reports all of them, not the first. An unknown name or a
  missing reference is an error that names it, never a silent default.
- **GEN-07 Tests are behaviour.** Assert what the command guarantees, not how it
  is implemented, and walk the matrix in a table: every accepted input shape and
  every rejected one, one named case per rule. Feed adversarial inputs (empty,
  malformed, hostile) and assert it returns rather than crashes; no network.
- **GEN-08 Run it before claiming it works.** Run the check script and then the
  real command; a passing unit test is not a working tool. Never report a result
  or a number you did not observe. Why: Evidence is a command and its output.
- **GEN-09 Reuse before reimplementing.** Check the standard library, existing
  dependencies and sibling repositories before writing parsing or format code
  again. When a crate owns the concept, depend on it by tag; a crate for one
  small function is not reuse. Why: A dependency is supply chain.
- **GEN-10 Docs state the present, research keeps the past.** `docs/` describes
  how the code works today, and the code wins on disagreement. `research/` is
  the decision log: options weighed, facts checked, traps found. A missing
  dependency capability goes in `GAPS.md`, worked around here, not forked.
- **GEN-11 One file, one idea.** ~100 lines per file is the target, not a gate:
  split along a real seam, never split a coherent type, never create a file per
  type. Delete what is no longer used; dead code and unused dependencies
  accumulate. Tests live beside their module, out of the implementation file.
- **GEN-12 English in the repository.** Identifiers, flags, file names, comments
  and commit messages are English; Portuguese only in output a Brazilian reads
  or in the conversation with the operator. History is append-only: a bad commit
  is fixed forward, never rewritten.
- **GEN-13 Comments explain why.** A comment states a non-obvious why (a
  measured fact, a quirk, a decision) and never narrates what the next line
  does. When a measurement contradicts an assumption, the fact is recorded where
  the next agent will look for it.
- **GEN-14 Show the diff before the change.** Show the diff before changing a
  file the operator owns. Keep formatting-only commits free of behaviour: the
  formatter runs once over the whole tree, never on just the lines you touched.
- **GEN-15 Enums over booleans.** Prefer an enum, even a two-variant one, to a
  boolean: `Mode::Strict` reads where `true` does not, and a third variant has
  somewhere to land. Keep a boolean only where the name says what `true` means
  and no third state is plausible.
- **GEN-16 Blank line before a block.** Open a new paragraph for a block: a
  blank line before an `if`, `match`, `switch`, loop or nested function, so the
  setup above it reads on its own and the branch starts a new one. Never glue a
  condition to the line that computes it.
- **GEN-17 Name a complex condition.** A long or compound condition becomes its
  own function, named after the condition it tests, so the `if` reads as a
  sentence and the condition is tested directly. A predicate buried inside a
  branch can only be tested through that branch.
- **GEN-18 Pure core, effects at the edge.** Functions that compute take their
  inputs and return a value; the ones that read files, the clock, the network or
  the environment are the edge and pass those values in. Pure functions test
  without a fixture and replay identically.
- **GEN-19 Coverage is a gate.** Measured line coverage (and branch coverage
  where the tool reports it) stays at 100%; 99.8% is the floor. An unreachable
  line carries an explicit exclusion naming why, and a covered line proves it
  ran, not that it is right. Why: Coverage finds the code nobody ran; assertions
  judge the rest.
- **GEN-20 Never weaken a test to pass.** A failing test is a finding, not an
  obstacle: fix the code, or fix the test when the test itself is wrong, and say
  so in the diff. Deleting or loosening a test to make the suite green is a bug
  and is reported as one.
- **GEN-21 Short functions at one level.** A function does one thing at one
  conceptual level and is read in one glance; a high-level step does not inline
  its low-level detail. Its name says what it did, so the caller reads as prose.
  Why: The computer does not care; the next reader does.
- **GEN-22 Default to private.** Every item is private until something outside
  needs it; widen to the module, then the crate, then the public API, one
  deliberate step at a time. Every public name is a promise you now have to
  keep.
- **GEN-23 A name says what it is.** A name says what a value is or what a
  function does: nouns for values, verbs for actions, the language's own casing
  and spelling. A name that needs a comment to be understood is not finished.
- **GEN-24 No nested if.** Never nest one `if` inside another: return early,
  fold the condition into one, match on it, or extract the inner branch into a
  named function. An `if` inside an `if` is a guard clause nobody wrote yet.
- **GEN-25 Inject dependencies, mock nothing.** A function's collaborators
  (clock, client, repository, path) arrive as parameters, supplied by the caller
  or the test. Tests pass a hand-written fake; never patch or mock a module: a
  mock asserts which calls were made, which is how the code works today, not
  what it does. Why: A fake tests behaviour; a mock tests the wiring.
- **GEN-26 Signatures name contracts, not implementations.** Parameters take an
  interface, trait or protocol (a reader, a cache, a clock), never the concrete
  class the code happens to use; the result is the concrete domain type the
  caller now owns. Whoever constructs the object chooses the implementation.
<!-- principles:end general -->

<!-- principles:begin rust -->
## Principles: rust

- **RUST-01 rustfmt and clippy are the gate.** `cargo fmt --all` formats the
  whole tree as one act, and `cargo clippy --workspace --all-targets -- -D
  warnings` stays silent; a warning is work, not noise. Fix the shape, never
  `#[allow]`: the allow hides the next one.
- **RUST-02 Edition 2024 compiles differently.** Edition 2024 fails what
  compiled a release ago: collapse nested `if let` into `if let ... && ...`,
  write `target_os = "macos"`, take over seven parameters as a struct,
  `env::set_var` is unsafe. Trust the compiler over memory.
- **RUST-03 Errors: anyhow at the edge, types inside.** `anyhow` at the binary
  edge only; the domain returns its own error type (usually `thiserror`), saying
  what went wrong in its own words and keeping the source. No `unwrap` or
  `expect` on a path that can fail, and no `Result<T, String>`: it breaks `?` at
  an `anyhow` edge. Narrows GEN-02.
- **RUST-04 Unsafe is forbidden, dependencies are earned.** A library opens with
  `#![forbid(unsafe_code)]`; a pure crate carries zero dependencies; a new
  dependency needs a use that justifies it; unused ones go (`cargo machete`).
- **RUST-05 Dispatch, surface, one module per concept.** `src/main.rs` parses
  and dispatches only; `src/cli.rs` is the clap surface
  (`src/cli/args/<name>.rs` when it grows); one module per concept; assets via
  `include_str!`; tests in `src/<module>/tests.rs`. A test-only wrapper is dead
  code: delete it.
- **RUST-06 Serialization lives on wire types.** `serde` derives live on the
  parse and emit structs at the edge, never on domain types, which carry
  behaviour and no format attributes. Narrows GEN-03.
- **RUST-07 Cargo.toml is a contract.** Edition 2024 and `resolver = "3"`;
  shared dependencies live in the workspace; `rust-version` is a promise to
  whoever builds next: a dependency needing a newer compiler means raising the
  floor or pinning the older version, and the commit says which and why.
- **RUST-08 RustDoc on what is public.** Public functions, types and modules of
  a library carry RustDoc (`#![deny(missing_docs)]`); comments inside explain a
  non-obvious why and never narrate the next line.
- **RUST-09 One check script, the same as CI.** The repository ships one check
  script (`cargo fmt --all -- --check`, clippy `-D warnings`, `cargo test
  --workspace`, plus the size gate if any) and CI runs it. Run that script
  before claiming anything is done.
- **RUST-10 Panics mark bugs, not bad input.** Deny `unwrap` in the crate
  (`#![deny(clippy::unwrap_used)]`; an override carries a comment). Input goes
  through a parse that returns an error, `panic!` marks a violated invariant,
  and the binary maps the result to exit code 0, 1 or 2 (usage).
- **RUST-11 Exploit the type system.** Newtype every identifier and unit of
  measure, carry states in enums with data, validate on construction, and use
  type states for transitions that only go one way. The compiler then rejects
  the wrong call before it is written. Narrows GEN-01.
- **RUST-12 Ownership before clone.** `clone()` is not how the borrow checker is
  satisfied: decide who owns the value, borrow or move it, and clone only where
  a second owner is real (an `Arc` is designed for that). Over-cloning is faking
  a garbage collector; clippy pedantic flags the needless ones.
- **RUST-13 Cargo audit and tree hygiene.** Dependencies are supply chain: run
  `cargo audit` on a cadence, use `cargo tree --duplicates` to collapse
  versions, and remove feature flags nothing uses, because a flag pulls code you
  do not run. Silence an advisory only with a written reason.
- **RUST-14 Compile time is a budget.** A workspace shares one target; a slow,
  rarely-changed crate moves to its own crate; macros and deep generics cost
  compile time; dependencies get `debug = "line-tables-only"` when no debugger
  is attached. Measure the build before guessing.
- **RUST-15 Coverage with llvm-cov.** Coverage is measured with `cargo llvm-cov
  --workspace --all-targets --fail-under-lines 100 --fail-under-functions 100`:
  the gate fails below GEN-19's floor, with regions reported alongside as a
  secondary signal. An unreachable line is an exclusion with a written reason,
  not a missing test.
<!-- principles:end rust -->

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
6. **Harness-agnostic.** Nothing in this repository may know about Hermes,
   OpenCode, Claude Code or any other agent runtime. The contract is the HTTP API
   and the `tt` CLI; runtime-specific behaviour (model routing, auto-claiming,
   prompt templates, alerting) belongs in an adapter or plugin that lives
   elsewhere. A card carries an agent's *name*, never its harness.
7. **Personal data never enters the tree, and never enters the history.**
   Hostnames, IP addresses, SSH aliases and the names of private projects do not
   belong in a public repository, in an example, in a fixture, or in a commit
   message — and a rewrite of the contents alone is not enough, because
   `--replace-text` does not touch commit messages or file paths. Two guards run
   in the gate: `scripts/check-leaks.sh` (generic: IPv4 literals, absolute
   `/Users` and `/home` paths, token-shaped strings) and, when configured, a
   **private denylist** read from `$TT_LEAK_DENYLIST` or
   `~/.config/leakguard/denylist.txt` — the list itself is personal data, so it
   never lives in the repository. Before anything is published, run
   `just leaks-history`: it scans every commit, which is the only mode that can
   see what is already committed.

## Layout

One crate, `trailchart`, with one module per layer.

| Module | Owns | May depend on |
|---|---|---|
| `state` | the card, the commands, the transitions | nothing in this crate |
| `protocol` | the wire: requests, read models, the error body | `state` |
| `store` | SQLite: cards, events, tokens | `state`, `protocol` |
| `cli` | `tt` | `state`, `protocol`, `store` |
| `server` | `trailchartd` | `state`, `protocol`, `store` |

`scripts/check-boundary.sh` greps each module's `use crate::…` lines and runs
inside the gate, so a path crossing a line fails the build instead of being
noticed in review. It stopped asking `cargo tree` when the five crates became one,
because cargo can no longer answer the question. `cli` and `server` are siblings:
never let one import the other. That seam is what keeps the server movable to its
own repository, and it is why the wire is defined once, in `protocol`, with a
golden-JSON test per request.

A layer becomes a crate of its own only when something outside this repository
needs it, which is not true today: the library surface exists for the two
binaries, not for downstream users.

## Projects

Every card belongs to exactly one project, named by a slug that also prefixes its
card ids (`demo-0007`). Three rules hold the model together:

- **A project must exist before a card lands in it.** An unknown slug is a 404
  (`no project 'ghost'`), never an implicit create; a typo must not fork the
  board.
- **A card never moves between projects.** The id would lie about where the card
  lives, and every file path derived from it would break.
- **Projects are structural, so a bound token may not create one.** An unbound
  agent token may partition the board; a token minted with `--project` acts only
  inside that project, and creating another is refused like any out-of-scope write.

`--project` narrows any read, and `TT_PROJECT` pins it for a session.

## Work starts on the board

New work begins as a card, never as an edit. Before the first line of code: a card
exists in `trailchart/trailchart/cards/` (this repository's own board) with the
intent in its body, the plan when the work needs one, and the acceptance in words a
reviewer can check. The card's id is what the commit message cites.

The order matters because the board is the thing being dogfooded: a change that
skipped the card is a change nobody can trace to a commitment, and a card that was
never closed is a lie the log will repeat.

```sh
tt --project trailchart new --title "<what changes>" --body "<why, and how you will know it worked>"
tt --project trailchart claim <id> --as <agent>
# ... work: the card file is the board, so there is nothing to sync afterwards ...
tt --project trailchart done <id> --reason "<what you did, and the test that proves it>"
```

This repository uses the default file mode, so there is no lease to renew: `tt renew`
and `settle` have nothing to act on, and a claim abandoned by an agent that died is
cleared explicitly with `tt take --reclaim <age> [--reason "<why>"]`. `tt pull` and
`tt push` are no-ops here — the files already are the board — and `export`/`import`
refuse, pointing at `new` and `check`.

## The Card trailer, and what the card body records

A commit names the card it serves in its trailer block, the last paragraph of
the message, so the link is machine-readable (`git log --format='%(trailers:key=Card)'`)
and survives a rebase:

```text
fix(board): claim keeps the dependency

Card: trailchart-0037
```

`Card:` may repeat, one per card the commit serves. A commit that serves no
card - a chore, a board commit, a fix to another repository's file - writes
`Card: none` with a `Why-not: <one line>`, so the gate can tell a deliberate
absence from a forgotten one. `tt hooks install` writes the tracked shim
`.githooks/commit-msg` and points `core.hooksPath` at it, and `tt init` does
that in a git work tree unless `--no-hooks` is given; `tt hook commit-msg
<file>` is what the shim runs, and what refuses a message that names a card
file that does not exist. `tt why <path>[:line]` and `tt explain <rev>` read
the chain back - blame or rev, commit, trailer, card body - and
`scripts/why.sh` is the same query as a standalone script.

The card body is the durable record of why, in sections a reader can find:
`## Decisions` (numbered; the evidence, and the rejected alternative with the
number that killed it), `## Done evidence` (what `--reason` carried - in file
mode the close writes this section itself), and a review under `## Review —
<reviewer>`. A `## Session` section is a pointer only: agent, model and the
session id. Transcripts are never copied into the tree: they are personal data
and they are not deterministic.

## Language rules

- Identifiers, parameters, flags, file names and **code comments in English**.
- Messages shown to users in English too, unless a document is explicitly in
  Portuguese.
- Commit subjects and bodies in English.

## Working style

- Run `./scripts/check.sh` (`just check` calls it) before claiming anything is
  done: layering, fmt, clippy `-D warnings`, tests. CI runs the same script, so
  green here is green there.
- Tests come with the code, in the same commit. A transition without a rejected
  case in the table is untested.
- Prefer small files (~100 lines is the target, not a hard gate). Split by
  responsibility, not to hit a number.
- When a needed capability is missing from a dependency or the framework, write
  it down in `GAPS.md` and work around it inside this repo; do not fork a
  dependency mid-slice.

## Using the board (for agents)

You do not set fields. You run verbs, and the machine decides the next state.

```sh
export TT_AGENT=<your name>
export TT_SERVER=https://<your-domain>       # omit for a local board (`tt init`)
export TT_TOKEN=tt_...                       # one per agent, shown once

tt status                       # what needs attention, in order
tt take                         # claim the longest-idle card
tt claim <id> --lease 14400     # or a specific one, for as long as you promise
tt renew <id> --lease 14400     # heartbeat: push the lease out as you work
tt block <id> --on human --reason "<the decision you need>"
tt block <id> --on dependency --depends-on <id> --reason "<what it waits for>"
tt done <id> --reason "<what you did, and the test that proves it>"
tt human-done <id> --reason "<what was done>"   # humans only, see below
tt show <id>                    # read before you write: this is your version
tt log <id>                     # the whole story: who, when, and how long in each state
```

- `done` is not accepted. Only a human `verify` sets `verified_at`; never report
  work as accepted when all you did was finish it.
- `tt log <id>` is the story rather than the state: every record with its own
  `#seq`, the actor, the states it moved between, the reason, and how long the card
  sat in each state. When a card is not where you expect, read it before guessing —
  "the previous agent released it" and "its lease expired while it was still
  working" look identical in `tt show` and nothing alike in the log.
- `human-done` is the human's own path for work they did by hand: it closes the
  card and records the acceptance in one step. It is human-scope only — an agent
  that runs it gets exit 7. If you finished the work, `tt done`.
- Exit 2 means someone moved the card: `tt show` again and retry with the
  version you just read. Never retry with a stale `--version`; pin `--event-id`
  when a call might have been applied before the network dropped.
- `tt renew <id> --lease 3600` is the heartbeat: it pushes `lease_expires_at` out
  without changing the state, the owner or the attempt counter, and it works on a
  lease that already lapsed (the card is still yours until something calls
  `settle`). Renew as you go; renewing is not progress, so it never counts as an
  attempt and never means the work is nearly done. If the card went back to the
  pool, only `tt claim` brings it back.
- Your token is you. `--as` must match your token, and the server refuses a
  request that claims another identity with someone else's token.
- Need a decision → `block --on human` with the exact question. Half-finished
  work marked done is worse than a blocked card.
- `--reason` is mandatory for `block`, `reopen` and `force-release`. Put the
  command you ran or the test that failed, not a feeling.

## Domain vocabulary

- **trailhead** — where a project starts.
- **off-trail** — a card whose owner stopped renewing its lease; reclaimed by
  `settle`.
- **sillage** — the wake a run leaves: its events, commits and evidence.
