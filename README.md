# trailchart

A board to track agents' work — and one that cannot lie about what is happening.

Repo: <https://github.com/signaes/trailchart>
Binary: `trailchart` (alias `tt`)

**Server:** one `trailchartd` behind Caddy, SQLite at
`/var/lib/trailchart/trailchart.db`, run by `trailchart.service`.
`deploy/example/` is the whole layout: rsync, build on the target, install,
restart, check `/health`.

## Quickstart

Local, as files: no database, no server, no token. `tt` reads and writes
`trailchart/<project>/` in the repository where the work happens, so the plan is
reviewed and versioned next to the code.

```sh
cargo install trailchart                                 # once: `tt` and `trailchart` on PATH
tt project new demo --title "Demo"                     # trailchart/demo/board.toml (version = 1) and cards/
tt new --title "Fold the 404 message"                  # card demo-0001, numbered for you
```

From there `TT_AGENT=hermes tt take` claims the longest-idle card, `tt status`
orders the board by what needs attention, and `tt check --dir .` validates every
manifest and card. `claim`, `renew`, `block` and `done` write the card file
itself. Nothing to initialise, nothing to keep running: git is the transport.

The server, when one machine should arbitrate for several: five commands.

```sh
docker compose up -d --build                                  # trailchartd, SQLite on a named volume
docker compose run --rm server token add human --scope human  # printed once: the referee's token
docker compose run --rm server token add hermes               # printed once: the worker's token
export TT_SERVER=http://127.0.0.1:9180 TT_TOKEN=tt_… TT_AGENT=human
tt --project demo new --title "Fold the 404 message"          # any unbound token may create one
```

The agent's shell is the same loop with its own token —
`export TT_TOKEN=<the hermes token> TT_AGENT=hermes`, then `tt take`. A project
is created once, by any unbound token; a token minted with `--project` acts only
inside its own and is refused everywhere else.

[Exit codes](#exit-codes) are the table a harness should branch on: `2` means the
card moved, so re-read it; `4` means that transition is illegal from here. `tt man`
prints the whole contract from the binary, offline and with no database, and
`skills/trailchart/` is the same contract as a skill an agent runtime can load.

## Status

| Slice | Scope | State |
|---|---|---|
| S0 | Card state machine, invariants, table-driven tests | **done** |
| S1 | SQLite persistence: cards, event log, tokens | **done** |
| S2 | `tt` CLI: local and remote, exit codes, idempotent events | **done** |
| S3 | `trailchartd`: HTTP API with bearer tokens | **done** |
| S3.5 | Cards as files (`export`, `new`, `import`, `pull`, `push`), `tt log` | **done** |
| S3.6 | File mode: `--source files` reads and writes the cards themselves (phase 1, opt-in) | **done** |
| S3.7 | File mode is the default source; the verbs that lose meaning refuse or no-op | **done** |
| S3.8 | One crate, one module per layer: five crates collapsed, the boundary check greps modules | **done** |
| S3.9 | `Card:` commit trailers, the commit-msg hook, `tt why` / `tt explain` | **done** |
| S4 | Human UI: login, board columns, comments | next |

## Why four states and not five

A card tracks one unit of work. Five states were proposed: *created/idle*,
*in_progress*, *paused*, *completed*, *restarted/revisited*. Two of them are not
states at all, and one is a field:

| Proposed | Reality |
|---|---|
| created or idle | `created` is `created_at`. A card is `idle` the moment it exists. |
| in_progress | Real. Carries `owner` + `lease_expires_at`, or it can never be reclaimed. |
| paused | Not a state: `blocked` with `blocked_on = self_pause`. |
| completed | Real, plus `verified_at`: agent-finished and human-accepted are different facts. |
| restarted or revisited | Not a state: `reopen` (`done -> idle`) plus the `reopens` counter. |

```
          claim                 block
  idle ──────────► in_progress ───────► blocked
    ▲                   │  │               │
    │ release/expiry    │  │ done          │ unblock
    └───────────────────┘  └──────┐        │
    ▲                             ▼        ▼
    │ reopen                    done ◄─────┘
    └─────────────────────────────┘
```

Plus two deliberate extra edges:

- `idle -> blocked`: you can park a card on a human decision before anyone starts.
- `human force-release -> idle` from `in_progress` or `blocked`: the referee's
  override when an agent dies without the lease lapsing.

`idle -> done` is deliberately **not** allowed: closing unworked cards is rare
enough that `claim` then `done` is acceptable friction, and it keeps the edge set
small. Revisit if it becomes annoying.

## Invariants

Checked at the start and end of every transition. A violation is a bug, never a
user error.

1. `in_progress` implies an owner and a lease.
2. A lease exists only in `in_progress`.
3. `idle` carries no owner and no blocking metadata.
4. `blocked` always has a reason.
5. `depends_on` is set exactly when `blocked_on = dependency`.
6. `verified_at` implies `done`.
7. `version >= 1`, and `updated_at >= created_at`.

## Concurrency

- `version` is the optimistic concurrency token: the caller sends the version it
  read, and a stale value is refused with `VersionConflict` instead of
  overwriting newer work.
- The lease makes a dead agent recoverable: `settle(card, now)` turns an expired
  claim back into `idle`, counting no attempt because nobody worked.
- `attempts` counts claims; `reopens` counts rejections. They are different
  signals: many attempts means the work is hard, many reopens means it was done
  badly.

## Acting on a card

| Actor | May | Refused unless it holds the card |
|---|---|---|
| agent | `claim`, `renew`, `release`, `block`, `unblock`, `done`, `reopen` | `renew`, `release`, `block`, `done` — each only while the card is `in_progress` |
| human | everything except `claim`; also `verify` and `force-release` | — |
| clock | `settle` only | — |

The right-hand column is the whole of the ownership check, and it is narrower
than "only on cards it holds" on purpose. Three verbs are deliberately open:
`reopen` acts on a `done` card, which has no owner left to compare against;
`unblock` acts on a `blocked` card to return it to the pool; and `block` from
`idle` parks a card nobody has claimed yet, so there is no holder to ask.

Humans do not hold cards. If you want the work done by yourself, give it to an
agent identity — the board coordinates work, and the human is the referee.

One card's life, and the single point where the human enters:

```mermaid
sequenceDiagram
    autonumber
    participant A as agent:hermes
    participant B as board
    participant H as human

    A->>B: claim demo-0007 --lease 3600
    B-->>A: in_progress, v2, owner hermes
    A->>B: renew demo-0007 --lease 3600
    B-->>A: in_progress, v3, attempts unchanged
    A->>B: done demo-0007 --reason "tests green"
    B-->>A: done, v4 - finished, not accepted
    H->>B: verify demo-0007
    B-->>H: done, v5 - acceptance recorded
    Note over A,B: if the agent dies instead, the lease<br/>lapses and settle returns the card to idle
```

## Install

```sh
cargo install trailchart                     # files in git: no listener, no HTTP client
cargo install trailchart --features remote   # + talk to a server someone else runs
cargo install trailchart --features server   # + `trailchartd`, for the host that serves a board
```

The server is a feature, off by default: one operator runs a daemon, every agent runs a
CLI, and the CLI should not carry a web server it will never bind. `--features server`
also gets you the HTTP API; a build without it still understands `--server` far enough to
say what is missing rather than quietly writing files.

From a checkout, the same binaries without the registry:

```sh
cargo build --release
install -m755 target/release/trailchart target/release/trailchartd ~/.local/bin/
ln -sf trailchart ~/.local/bin/tt
```

That is the whole install: with no `--db` and no `TT_SERVER`, `tt` works on the
`trailchart/` directory at or above the working directory — the files are the
board, and no database is opened.

A database is optional and always explicit, never a prerequisite:

```sh
tt init --db ~/.local/share/trailchart/trailchart.db   # only for the SQLite board
```

## Projects

The board is partitioned. Every card belongs to exactly one project, and the
one named `main` holds everything created before projects existed.

```sh
tt project new demo --title "Demo"     # unbound tokens; the slug prefixes its card ids
tt project ls                          # slug, card count, title
tt --project demo status               # narrow any read
TT_PROJECT=demo tt claim demo-0007     # or pin it for a session
```

An unknown project is an error (`no project 'ghost'`, exit 3), never created on
the fly: a typo must not fork the board. Card ids stay globally unique, so a
repository can namespace its cards by prefixing them with the project slug.

## Card files

A card **is** a file: TOML front matter for the facts, markdown for the prose. That
is the default mode — with no `--db` and no `--server`, these files are the board.
The picture below is the other mode, where a database or a server owns the truth
and a file and a board answer different questions, with nothing crossing in the
direction it does not belong:

```mermaid
flowchart LR
    repo["trailchart/demo/<br/>board.toml + cards/0001.md<br/>intent - what this repository needs"]
    board[("the board<br/>truth - owner, lease,<br/>attempts, acceptance, the log")]

    repo -- "export, new" --> board
    repo -- "import - cards the board has never seen" --> board
    repo -- "push - at most one legal command per card" --> board
    board -- "pull - state, owner, attempts, acceptance" --> repo
```

Nothing goes the other way: no lease, no token and no event log ever enters git,
because git has neither a clock nor an identity to enforce them. `CardDoc` renders it canonically, so a write that changes
nothing produces no diff, and the layout is fixed by the struct:

```text
+++
id = "demo-0007"
title = "Fold the 404 message into the protocol crate"
state = "idle"
created = "2026-12-10T11:00:00Z"
+++

The remote backend prints the message twice.
```

`state` in the file is the truth in the default mode, and the repository's intent
when a database owns the board; `owner`, `claimed_at` and `verified_at` are written
by the verbs (`claim`, `done`, `verify`) and never by hand, and `tt pull` copies
those facts from the board when one exists. In the default mode the four transfer
verbs retire: `export` and `import` refuse, `pull` and `push` are no-ops, because
the files already are the board. `check`
refuses a file whose id does not match its project directory, whose blocked state
has no reason, or whose acceptance (`verified_at`) is earlier than its `created`:
an acceptance that predates the card is a merge artefact or a hand edit, and it
names both instants when it says so.

A repository holds as many projects as it needs, one directory each:

```text
trailchart/
  demo/
    board.toml          # version = 1, slug = "demo", title
    cards/
      demo-0001.md
  agent-configs/
    board.toml
    cards/
      agent-configs-0001.md
```

`board.toml` carries `version` on its first line, then `slug`, `title` and an
optional `description`. The version is the *file format*, not the crate's: it is
`1` today, `tt` writes it, and a manifest with no version or one this build does
not know is refused with a message naming the version it understands, rather than
half-read. A format that is about to be somebody else's data has to say which
format it is before there is a second one.

```sh
tt --project demo export --dir .              # write the project's cards from the board
tt --project demo new --title "Fix rounding"  # next number, on the board and on disk
tt check --dir .                              # every manifest and card, exit 4 on problems
tt import --dir .                             # create cards that exist only in files
tt pull --dir .                               # copy state, owner, attempts, acceptance into files
```

The directory decides the project, not the client: `import` files each card into
the project of the directory it sits in (`trailchart/demo/cards/demo-0007.md`
lands in `demo`), so a repository with several projects needs no `--project` at
all. `--project` only narrows `import` and `pull` to one of the projects the
directory actually holds; naming one it does not hold is a usage error (exit 1)
that lists both what was asked for and what is there.

`new` starts the project too, under the same rule as `tt project new`: an unbound
token may, a project-bound one gets a 403 naming its binding.

The directory name and the manifest's `slug` must agree, card ids are
`<slug>-<number>`, and a card never moves project: its id is its path. A project
directory owns only the cards in it — it is a subset of the project, never a
mirror, so `export` writes what it was given and `check` says nothing about cards
that live elsewhere.

### The files as the board (the default)

With neither `--db` nor `--server`, the cards are the board: `claim`, `done`,
`block`, `reopen`, `verify` and the rest read and write `trailchart/<project>/cards/`
directly, with no database and no server. `--source db` (or `--db`) keeps the old
behaviour explicit, `--source files` names the files again, and an explicit
`--source` that contradicts `--db` or `--server` is a usage error naming both
rather than a silent winner. Nothing is inferred from the working tree: export
`TT_DB` and that database is used even though `trailchart/` sits right there.

Each write is a read-modify-write of one file under `flock` on
`trailchart/<project>/.lock`. A file has no `version`, so a git conflict is the
arbitration and `claimed_at` is how a stale claim stays visible. `tt log` is
`git log --follow` on the card file, and `tt new` allocates the highest number
plus one without filling a gap.

Nothing expires without a clock, so a stale claim takes an explicit act:
`tt take --reclaim 2h` force-releases every claim older than the age and claims
nothing, and `tt force-release <id> --reason <why>` clears one by name. `renew`,
`settle`, `events` and the token verbs refuse here, each naming the mode; `export`
and `import` refuse because there is no second side, while `pull` and `push` are
no-ops that say so.

### The Card trailer and the commit hook

A commit names the card it serves in its trailer block — the last paragraph of
the message — so the link is machine-readable and survives a rebase:

```text
fix(board): claim keeps the dependency

Card: demo-0007
```

`Card:` may repeat, one per card the commit serves. A commit that serves no card
writes `Card: none` with a `Why-not: <one line>`, so a missing link is a
decision rather than an omission.

```sh
tt hooks install              # writes .githooks/commit-msg and sets core.hooksPath;
                              # `tt init` does it in a git work tree unless --no-hooks
tt hooks status               # installed | not installed | conflict: <where>
tt doctor                     # the same state beside the resolved target
tt why src/lib.rs:42          # blame the line, read the Card trailer, print the card
tt explain v0.4.0             # the same query starting from a commit
```

`tt hook commit-msg <file>` runs in the hook: outside a `trailchart/` tree it
exits 0, and inside one it refuses (exit 4, every problem at once) a message
with no `Card:` trailer, one naming a card file that does not exist, or
`Card: none` without a `Why-not:`. A `core.hooksPath` another manager owns
(husky, lefthook, the pre-commit framework) is named and left alone, never
overwritten. The shim looks for `tt` on PATH and then in `~/.local/bin`, and
passes the commit through with a warning when neither resolves.

`tt why` and `tt explain` print the card's id, state, title, and its
`## Decisions` and `## Done evidence` sections verbatim — the durable "why"
record, kept in the card body next to the code. In file mode `tt done --reason`
writes the close evidence into that section itself.

## Layers

One crate, `trailchart`, with one module per layer.

| Module | Owns | May depend on |
|---|---|---|
| `state` | the card, the commands, the transitions | nothing in this crate |
| `protocol` | the wire: requests, read models, the error body | `state` |
| `store` | SQLite: cards, events, tokens | `state`, `protocol` |
| `cli` | `tt`, the agent's interface | `state`, `protocol`, `store` |
| `server` | `trailchartd`, the HTTP API | `state`, `protocol`, `store` |

```mermaid
flowchart TD
    cli["cli<br/><code>tt</code>"]
    server["server<br/><code>trailchartd</code>"]
    store["store<br/>SQLite: cards, events, tokens"]
    protocol["protocol<br/>one wire, one card format"]
    state["state<br/>four states, transitions, invariants"]

    cli --> protocol
    server --> protocol
    store --> protocol
    protocol --> state
    cli -. "HTTP, not a module import" .-> server
```

`scripts/check-boundary.sh` enforces that table and runs in `just check` and in
CI, so a dependency crossing a line fails the build instead of being noticed in
review. `cli` and `server` are siblings: neither imports the other, which is what
would let the server move to its own repository without touching the core.

## How an agent uses the board

Agents coordinate through six verbs. Every command prints one line; `--json`
prints the full card or outcome.

### Give this to your agent

Paste it into whatever file holds your agent's instructions. It is the short
form; `tt man` is the long one, and it comes out of the binary, so it cannot
drift from the CLI.

```text
You coordinate work through a trailchart board with the `tt` CLI. Six verbs:
take/claim, renew, release, block, done, show.

- `tt take` reclaims lapsed leases and claims the longest-idle card;
  `tt claim <id> --lease <seconds>` takes a specific one. `tt show <id>` before
  you write: that is the version you are acting on.
- Renew, or release. A claim carries a lease: push it out with
  `tt renew <id> --lease 3600` before it lapses, or hand the card back with
  `tt release <id>`. Renewing is not progress and never counts as an attempt.
- Stuck on a decision? `tt block <id> --on human --reason "<the decision you
  need>"` rather than guessing. It is the only state that outlives the lease.
- Finish with `tt done <id> --reason "<what changed, and the test that proves
  it>"`. `done` is not accepted: only a human `verify` sets `verified_at`. Never
  report finished work as accepted.
- Exit 2 means the card moved under you: re-read with `tt show <id>` and retry
  from what you just read. 0 ok, 1 usage, 2 conflict, 3 no such card, 4 illegal
  transition (do not retry), 5 transport or database, 6 bad token, 7 forbidden.
- Link the commit to its card: `Card: <id>` in the message's last paragraph
  (repeatable), or `Card: none` with `Why-not: <one line>`.
- `tt man` prints the full contract from the binary. This is the short form.
```

```sh
export TT_AGENT=hermes
export TT_SERVER=https://<your-domain>       # omit for a local board
export TT_TOKEN=tt_...                       # from `tt token add hermes`

tt take                       # reclaim stale leases, claim the longest-idle card
tt claim demo-rounding        # or claim a specific card
tt renew demo-rounding --lease 7200  # push the lease out; state and attempts hold
tt block demo-rounding --on human --reason "which rounding rule?"   # the decision you need
# or wait for another card; --depends-on is legal only with --on dependency:
tt block demo-rounding --on dependency --depends-on demo-0031 --reason "waits for the rounding fix"
tt done demo-rounding --reason "tests green"
tt human-done demo-rounding --reason "fixed by hand, no agent involved"   # human token
tt status                     # what needs attention, in order
tt show demo-rounding         # the card and its most recent transitions
tt log demo-rounding          # everything that ever happened to it
tt events --since 12h --actor agent:hermes   # what one agent did today
tt claim demo-rounding --event-id 8f3c…   # pin the id so a retried call is a no-op
```

### History

The history is append-only and never enters git. One record per event, and
creation is an event like any other:

```
$ tt log demo-rounding
2026-12-10T19:51:17Z        2d  #25     reopened        done -> idle               human                2d  (no tests)
2026-12-10T19:51:17Z        2d  #24     completed       in_progress -> done        agent:hermes         1h  (shipped)
2026-12-10T19:51:17Z        2d  #23     claimed         idle -> in_progress        agent:hermes          -
2026-12-10T19:48:02Z        2d  #22     created         - -> idle                  agent:hermes          -
```

`#seq` is the record's own identifier, assigned by the database; it is unique
across the whole board, so logs from different cards can be merged and ordered by
one key, while `version` stays per-card for optimistic concurrency. The last
column is how long the card stayed in the state it left, and the story opens with
`created` because a history that begins at the first `claim` begins mid-sentence.

The creation record carries `version` 0 — a card's first version is 1, so it never
collides with a transition — and names the token that asked for the card when one
did: over HTTP it is `create_as` and the token's identity, on a local board it is
`system`, because no token is involved. A board upgraded from an older schema
gets one `created` row per card with `system` as the author, which is the honest
answer: the board wrote it on behalf of nobody.

`tt events` takes `--card`, `--actor` and `--since` (`30m`, `12h`, `7d`,
`2026-12-01`, or a full ISO instant), and `--limit 0` returns every record. Every
verb accepts `--json`; events come back as an array carrying `seq`, `at` (epoch,
for machines) and `at_iso` (the instant, for whoever reads it).

`git` has no clock and no identity to enforce, so the log stays on the server,
where it cannot be edited.

Every command carries an idempotency key. By default one is generated per
invocation; pin it with `--event-id` (or `TT_EVENT_ID`) and a retry after a
timeout replays the stored result instead of applying the command twice.

Rules the CLI enforces, so an agent cannot get them wrong:

- An agent acts within the ownership check of the table above: `renew`, `release`,
  `block` and `done` are refused while another agent holds the card, and
  `reopen`, `unblock` and `block` from `idle` are open by design. `done` does
  **not** mean accepted — a human has to `verify`, and `verified_at` is the field
  that proves it.
- `block --on human` is how an agent asks for a decision. It is the only state
  that survives lease expiry, which is why the board puts it first.
- `--reason` is mandatory when blocking, reopening and force-releasing. Evidence
  is not optional.
- `tt human-done` is the path for work you did by hand: it closes the card and
  records the acceptance in the same step, and clears `owner` so no agent is
  credited with it. Nothing else changes — the event is `human_completed`, which
  is deliberately not the same fact as an agent's `completed` plus a human's
  `verified`.
- The board is harness-agnostic: the HTTP API and `tt` are the whole contract.
  Runtime-specific behaviour (which model a harness uses, when it auto-claims)
  belongs in an adapter outside this repository.

`tt renew` is a heartbeat: it pushes `lease_expires_at` out without changing the
state, the owner or the attempt counter, and it works on a lease that already
lapsed (the card is still yours until something calls `settle`). Take long work
with `--lease` and renew as you go; renewing is not progress, so it never counts
as an attempt and never implies the work is nearly done.

## Exit codes

| Code | Meaning | What an agent should do |
|---|---|---|
| 0 | ok | continue |
| 1 | usage or invalid input, including server mode with no token at all | fix the command line |
| 2 | version conflict | re-read (`tt show`) and retry |
| 3 | no such card | stop; the card does not exist |
| 4 | rejected by the state machine, or a file `check`/`push` found problems in | the transition is illegal from here |
| 5 | database or network trouble | retry with backoff |
| 6 | unknown or revoked token | stop; ask for a token |
| 7 | token scope does not allow this | stop; human-only action |

Two numbers do the work a third would blur: a token that is *missing* is a
command-line mistake, so it is exit 1 and no request leaves the machine, while
exit 6 means the server saw a token it will not accept. And exit 4 covers
repeating an accepted transition — a second `verify` on an already-accepted card
changes nothing and is refused like any other illegal move.

## Server

`docker compose up -d --build` runs this on a volume, with a token minted
inside the container — that is the [Quickstart](#quickstart) route. On a host
you already own, the same three steps by hand:

```sh
# On the host that owns the database: mint a token, printed once.
tt token add hermes --db /var/lib/trailchart/trailchart.db
tt token add human --scope human --db /var/lib/trailchart/trailchart.db
trailchartd --db /var/lib/trailchart/trailchart.db --bind 127.0.0.1:9180
```

`trailchartd` trusts the network boundary: bind it to loopback and put TLS in
front (Caddy, nginx). Tokens are stored as SHA-256, the plaintext is never
persisted, and `human`-scope tokens are required for `verify`, `force-release`
and token administration.

A token also says *where* it may act. An agent token can be bound to one project:

```sh
tt token add scout --project demo      # acts on demo, and nowhere else
tt token ls                            # handle, agent, scope, project, live/revoked
tt token revoke --id 1a2b3c4d          # one row
tt token revoke --agent scout          # every token that agent owns
```

The binding comes from `--project` on that command, or from `$TT_PROJECT` when a
session pins one. The rule is a wall, not a hint: a bound agent token that touches
a card in another project gets `403` naming both projects, and creating without
`--project` lands in its own project rather than the default one. A human token
cannot be bound at all. A **human token spans every
project** — that is the decision recorded in `trailchart/trailchart/cards/trailchart-0003.md`.
Tokens minted before the column existed are unbound and keep working unchanged.

The `--id` is a handle: the first 8 hex characters of the hash. It names the row
for `revoke` and authenticates nothing. An ambiguous prefix is refused with the
number of matches instead of being guessed, and revoking the same handle twice is
a no-op that still succeeds.

The database carries its own schema version (`PRAGMA user_version`) and upgrades
in place when a newer build opens it — no dump, no manual step. A database written
by a *newer* build is refused with a message naming both versions instead of being
half-read, and every upgrade is covered by a test that opens a database from
before the change.

## Develop

```sh
just check   # fmt + clippy -D warnings + test
just e2e     # real server + real tokens + real CLI against a temp database
```