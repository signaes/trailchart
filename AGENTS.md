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
