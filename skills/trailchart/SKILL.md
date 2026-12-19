---
name: trailchart
description: "Coordinate work through the trailchart board with tt."
version: 0.1.0
metadata:
  hermes:
    tags: [coordination, work-queue, cli, agents]
---

# Working through a trailchart board

## When to Use

- More than one agent, or an agent and a human, work on the same set of tasks.
- Work must survive an agent dying mid-task (a claim that expires) instead of
  being silently abandoned.
- Something has to be trusted as *done* — finished by an agent is not accepted
  by a human.

## The loop

```sh
export TT_AGENT=<your name>
export TT_SERVER=https://tt.example.com   # omit to use the repository's trailchart/ files
export TT_TOKEN=tt_...                    # one per agent, shown once

tt status                      # what needs attention, in order
tt take                        # reclaim lapsed leases, claim the longest-idle card
tt claim <id> --lease 3600     # or a specific card; renew before the lease lapses
tt renew <id> --lease 3600     # heartbeat: state, owner and attempts hold
tt block <id> --on human --reason "<the decision you need>"
tt done <id> --reason "<what you did, and the test that proves it>"
tt show <id>                   # read before you write: this is your version
tt log <id>                    # every record: who, when, how long in each state
```

## Rules that decide whether the board is trustworthy

- **`done` is not accepted.** Only a human `verify` sets `verified_at`. Never
  report work as accepted when all you did was finish it.
- **Renew, or release.** A claim carries a lease; when it lapses the card returns
  to the pool and `attempts` records that someone tried. Renewing is not progress
  and never counts as an attempt.
- **Exit 2 means someone moved the card.** `tt show` again, retry with the version
  you just read. Never retry with a stale `--version`; pin `--event-id` when a call
  might have been applied before the network dropped.
- **`tt human-done` is for humans**, for work done by hand: it closes the card and
  records the acceptance in one act. An agent that runs it gets exit 7.
- Exit codes: `0` ok, `1` usage, `2` conflict, `3` not found, `4` rejected,
  `5` transport or database, `6` bad token, `7` forbidden. Branch on them.

## Cards in a repository

A project lives as files — `trailchart/<project>/board.toml` plus
`cards/NNNN.md` — so the plan is reviewed and versioned next to the code. With no
`--db` and no `--server`, the files *are* the board — `claim`, `done`, `block` and `verify` are read-modify-write on the card
file, under a lock, so several agents on one machine can share it.

```sh
tt new --title "<work>"     # the next number in this project's cards/
tt status                   # computed from the files
tt check --dir .            # refuses a malformed or inconsistent file
tt log <id>                 # git log --follow on the card file
```

`export`, `import`, `pull` and `push` exist for the database and server modes; in
the default mode they retire (a repository already is the board) and say so.

The file carries **intent**; the board carries **what is true** (owner, lease,
attempts, acceptance). A lease, a token or the event log never enters git — git
has neither a clock nor an identity to enforce them.

## Link the commit to its card

Every commit names the card it serves in the message's last paragraph — the
trailer block git itself reads:

```text
fix(board): claim keeps the dependency

Card: demo-0007
```

`Card:` may repeat; a commit that serves no card writes `Card: none` with a
`Why-not: <one line>`. `tt hooks install` (or `tt init` in a git work tree)
writes `.githooks/commit-msg`, which runs `tt hook commit-msg` and refuses a
message that names a card file which does not exist. `tt why <path>[:line]` and
`tt explain <rev>` read the chain back and print the card's `## Decisions` and
`## Done evidence` sections.

## The full contract

`tt man` prints the complete agent manual from the binary, offline and without a
database: lifecycle, verbs, states, errors, the log, the file workflow, tokens.
`tt man <section>` prints one section.
