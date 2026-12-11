# trailchart — manual for agents

You coordinate work through a board. A card is one unit of work. The machine
decides the states; you run verbs and read what comes back. There is no field to
set and no record to edit.

Configure once per session; `tt doctor` prints how the CLI resolved it:

```sh
export TT_SERVER=https://<your-domain>   # omit for a local board
export TT_TOKEN=tt_...                       # your token, shown once when minted
export TT_AGENT=hermes                       # your name: what --as defaults to
export TT_PROJECT=demo                       # optional: pin one project
```

`tt --help` lists every flag. `tt man` prints this file.

## lifecycle

A card is created `idle`, at version 1, with no owner and no lease. It moves only
along these edges:

| From | Verb | To | Who |
|---|---|---|---|
| — | `add`, `new`, `import` | `idle` | whoever creates it |
| `idle` | `claim`, `take` | `in_progress` | an agent |
| `in_progress` | `renew` | `in_progress` | the owner |
| `in_progress` | `release` | `idle` | the owner |
| `idle`, `in_progress` | `block` | `blocked` | the owner, or anyone from `idle` |
| `blocked` | `unblock` | `idle` | anyone |
| `in_progress`, `blocked` | `done` | `done` | the owner; from `blocked` anyone may |
| `done` | `reopen` | `idle` | anyone; `reopens` +1 |
| `done` | `verify` | `done` | a human; sets `verified_at` |
| `idle`, `in_progress` | `human-done` | `done` | a human; sets `verified_at` |
| `in_progress`, `blocked` | `force-release` | `idle` | a human |
| `in_progress` | the clock (`settle`) | `idle` | the system |

Every accepted transition increments `version` — `renew` and `verify` included,
even though neither changes the state. `idle -> done` is not an edge: claim the
card, then finish it.

`done` is not `accepted`. `done` means the work finished; `verified_at` means a
human accepted it. Only `verify` sets it (or `human-done`, when the human did
the work). Report finished work as finished, never as accepted.

## verbs

These flags work on every verb: `--source files`, `--db <path>`, `--server <url>`,
`--token <t>`, `-p/--project <slug>`, `--json`, `--event-id <id>`. Each reads an
environment variable too: `TT_SOURCE`, `TT_DB`, `TT_SERVER`, `TT_TOKEN`,
`TT_PROJECT`, `TT_EVENT_ID`.

`--version` is optional everywhere. Leave it out and the CLI reads the card and
uses the version it just saw. Pass the version from `tt show` when the board must
prove you acted on what you read.

| Verb | Flags | What it does |
|---|---|---|
| `status` | — | The board, bucketed by where it needs you. |
| `take` | `--as` `--lease` | Reclaim lapses, claim the longest-idle card. |
| `claim <id>` | `--as` `--lease` `--version` | `idle -> in_progress`; `attempts` +1. |
| `renew <id>` | `--as` `--lease` `--version` | Push your lease out; nothing else moves. |
| `release <id>` | `--as` `--reason` `--version` | Hand it back to the pool. |
| `block <id>` | `--on` `--reason` `--depends-on` `--as` `--version` | Park it; name the blocker. |
| `unblock <id>` | `--as` `--version` | Clear the block; the card is `idle` again. |
| `done <id>` | `--as` `--reason` `--version` | Finish; it now awaits verification. |
| `reopen <id>` | `--as` `--reason` `--version` | Reject finished work; `reopens` +1. |
| `verify <id>` | `--version` | Accept finished work. Human only. |
| `force-release <id>` | `--reason` | Override a live claim. Human only. |
| `human-done <id>` | `--reason` `--version` | Work done by hand; accept it too. Human only. |
| `settle` | — | Reclaim lapsed leases and claim nothing. |
| `show <id>` | `--events <n>` | The card plus its last `n` events (default 10). |
| `log <id>` | — | The whole history, newest first. |
| `events` | `--card` `--actor` `--since` `--limit` | Recent events, board-wide. |
| `list` | `--state` `--owner` | Cards, newest activity first. |

Defaults and traps:

- `--lease` is seconds, default 1800, measured from now — it does not add.
- `--as` is required on `take`, `claim`, `renew`, `release`, `done`; it defaults
  to `human` on `block`, `unblock`, `reopen`; it does not exist on `verify`,
  `force-release` or `human-done`, which always act as the human.
- `--reason` is mandatory on `block`, `reopen` and `force-release`, and refused
  when empty; whitespace counts as empty. Elsewhere it is optional but recorded.
- `--on` is `human`, `dependency` or `self`. `--depends-on` is required exactly
  with `dependency`, and refused with the other two.
- `--limit` defaults to 50; `0` means every record.
- `force-release` takes no `--version`: it reads the card and exits 2 if the card
  moved before the write.
- `show --events 0` prints the card with no history.

Other verbs: `add <id> [--title] [--body]` creates a card with an id you choose;
`init` creates the local database; `project new <slug> [--title]` and
`project ls` are human-only; `doctor` prints the resolved target and card counts.
The repo verbs (`check`, `export`, `new`, `import`, `pull`, `push`) are in
`files`; the token verbs are in `tokens`.

## states

| State | Claimable | Owner | Where you stand |
|---|---|---|---|
| `idle` | yes | none | Ready; claim it, or block it. |
| `in_progress` | no | the claimer | Live lease; owner or human only. |
| `blocked` | no | the last holder | Read why; `unblock` frees it. |
| `done` | no | who finished | `verified_at` says accepted. |

Only the agent holding an `in_progress` card — the same `--as` — or a human may
`renew`, `release`, `block` or `done` it. A `blocked` card is not claimable, and
`unblock` returns it to the pool rather than to its previous owner: claim again to
resume. A `done` card is never claimable; `reopen` is the only way back.

`status` buckets cards as NEEDS YOU (every blocked card), REVIEW (done and
unverified), OFF TRAIL (lease lapsed, not yet reclaimed), IN PROGRESS, IDLE and
DONE (accepted).

One invariant per state, checked before and after every transition; a violation
is a bug in the board, not something you caused:

| State | Invariant |
|---|---|
| `idle` | no owner, no lease, no blocking fields, no `depends_on` |
| `in_progress` | an owner and a lease, always |
| `blocked` | a non-empty reason; `depends_on` exactly with `dependency` |
| `done` | no lease; `verified_at` only here, and only after a human accepts |
| any | `version >= 1`, and `updated_at >= created_at` |

A lapsed lease does not move the card by itself. It stays `in_progress` and stays
yours until `tt settle` or another agent's `tt take` runs the reclaim; until then
`renew` still works. Watch for the card under OFF TRAIL, and read `tt show`
rather than assuming your lease is alive.

`attempts` counts claims and `reopens` counts rejections. Many attempts means
hard work; many reopens means it was done badly.

## errors

Error text goes to stderr, one line, prefixed `tt: `. `--help` and `--version`
exit 0.

| Code | Meaning | Do this |
|---|---|---|
| 0 | ok | Continue. |
| 1 | usage or bad input | Fix the command line; the message names the field. |
| 2 | someone moved the card | `tt show <id>`, retry with the new version. |
| 3 | no such card | Stop; `tt list` shows what exists. |
| 4 | the machine refused | Read the message; change the verb. |
| 5 | transport or database | Retry with backoff, same `--event-id`. |
| 6 | unknown or revoked token | Stop; ask your operator for one. |
| 7 | the token forbids this | Stop; the identity or project is wrong. |

- Exit 1 is your typo: unknown flag, unknown state name, bad `--since`, malformed
  `--as`, or server mode with no `--token` at all.
- Exit 2 names both versions (`you had version 4, it is 6`). Re-read with
  `tt show` and retry with the version you just read. Never retry the stale one.
- Exit 3 also covers an unknown project slug and an unknown token handle. A
  project is never created implicitly; a typo must not fork the board.
- Exit 4 covers `done` on an `idle` card, `claim` on a live one, `claim --as
  human`, an empty `--reason`, `--depends-on` with `--on human`, a second
  `verify`, and a `check` or `push` that found problems. Repeating it changes
  nothing; the state is the answer.
- Exit 5 means the write may still have landed. Retry with the same `--event-id`
  and the replay is free.
- Exit 6 is missing, unknown or revoked. Exit 7 is a valid token that is not
  allowed to do this; a different verb will not help.
- A replayed call is not an error: with a pinned `--event-id` the CLI prints
  `(already applied)` and exits 0.

## log

`show` is the state; the log is the story. When a card is not where you expect,
read the log: "the previous agent released it" and "its lease expired while it
worked" look the same in `show` and nothing alike here.

```sh
tt show <id> --events 5              # card, then its 5 most recent transitions
tt log <id>                          # everything that happened, newest first
tt events --card <id> --limit 0      # one card, every record
tt events --actor agent:hermes --since 12h
```

`tt log` prints one row per record: the instant, age, `#seq`, kind, `from -> to`,
actor, the time the card spent in the state it left, and the reason.

- `#seq` is the record's own id, assigned by the store and unique across the
  whole board, so logs from different cards merge on one key. `version` stays per
  card. `#-` marks a record that was never stored.
- The log is append-only and lives on the server beside the cards. Git has no
  clock and no identity to enforce, so nothing of it enters a repository.
- Creation is a recorded event: kind `created`, version 0, actor = the identity
  that asked (the token, over a server; `system` on a local board). On a board
  migrated from an older schema the row is synthesized at read time, with actor
  `-` and no `#seq`.
- `--since` accepts `30m`, `12h`, `7d`, `2026-12-01` (midnight UTC) or a full
  instant `2026-12-01T10:00:00Z`. Anything else is exit 1.
- `--actor` is `human`, `system` or `agent:<name>`.
- The server caps `--limit` at 500; `0` is unbounded.

`--json` returns an array of events; each carries `seq` (null for the
synthesized row), `at` (epoch seconds, for machines) and `at_iso` (the instant,
for reading), plus `kind`, `actor`, `from`, `to`, `reason` and `version`.
`tt show --json` returns `{ "card": …, "events": […] }`.

## files

A card can live in a repository as a file. The layout is fixed:

```text
trailchart/
  demo/
    board.toml            # slug = "demo", title
    cards/
      demo-0001.md
```

`board.toml` carries `slug`, `title` and an optional `description`. The directory
name and the slug must agree, and cards in it are named `<slug>-<number>`. A card
file is `+++`-fenced TOML front matter, then markdown:

```text
+++
id = "demo-0007"
title = "Fold the 404 message into the protocol crate"
state = "idle"
created = "2026-12-10T11:00:00Z"
+++

The remote backend prints the message twice.
```

The file carries intent — what this repository needs — unless `--source files`
is given (below), when the file is the whole board. Otherwise the board carries
truth — who holds the card, how many attempts it took, whether it was accepted.
`state` in the file means "ready", not "unclaimed"; `pull` overwrites it with the
board's, so a pull followed by a push sends nothing.

| Verb | Direction | What it does |
|---|---|---|
| `export` | board to files | Needs `--project`; writes its cards. |
| `new` | both | Next number, board and file; a human act. |
| `import` | files to board | Only cards the board has never seen. |
| `pull` | board to files | Existing files only; never creates one. |
| `push` | files to board | One legal command per card; exit 4 on the rest. |
| `check` | read only | Manifests and cards; exit 4 on problems. |

```sh
tt --project demo export --dir .          # board -> trailchart/demo/cards/
tt --project demo new --title "Fix rounding"
tt check --dir .                          # exit 4 lists every problem
tt --project demo import --dir .          # files -> board, unseen cards only
tt pull --dir .                           # owner, attempts, acceptance -> files
tt push --dir . --as hermes               # files -> board, one command per card
```

`--dir` takes the repository root or the `trailchart/` directory itself; leave it
out and the nearest `trailchart/` at or above the working directory is used.

- `export` refuses a card whose id is not `<slug>-<number>`; file-backed cards are
  numbered per project, and renaming one silently would make its path lie.
- `new` creates the project too when the board does not know it. That is
  structural, so an agent token gets 403 there, exactly as on `project new`.
- `import` leaves existing cards alone and never edits one. Each card lands in
  the project of the directory it sits in — `trailchart/demo/cards/demo-0007.md`
  is a `demo` card — so a multi-project repository imports without `--project`.
  `--project` only narrows the run to one of the projects the directory holds;
  naming one it does not hold is exit 1 and names both.
- `pull` writes state, owner, attempts, the block and `verified_at`, and never
  touches your title, body or `depends_on`. A second pull produces no diff.
- `push` derives one event id per card and transition, so re-running it never
  applies twice. As a human it may `human-done` an unstarted card; as an agent it
  must find the card claimed first.
- `check` refuses an id that does not match its directory, an empty title, a
  blocked card without `blocked_on` and `blocked_reason`, `verified_at` on a card
  that is not `done`, a `verified_at` earlier than `created` (acceptance cannot
  predate the card, and the message names both instants), a malformed timestamp,
  a malformed `depends_on`, a duplicate id, and a same-project dependency that no
  file provides.
- A card never moves project: its id is its path.
- Nothing git cannot enforce ever enters git: no lease, no token, no event log.

### `--source files`: the files are the board

Pass `--source files` (or `TT_SOURCE=files`) and `tt` reads and writes
`trailchart/<project>/cards/` directly: no database, no server, no token. This
is opt-in; without the flag the database stays the default. Asked for by name it
wins over `--db` and `TT_SERVER`: nothing is inferred from what happens to be
set. It is the first half of a deliberate flip, so a half-built file backend can
never be what loses a claim.

- The same verbs work: `claim`, `release`, `done`, `reopen`, `block`, `unblock`,
  `verify`, `human-done`, `take`, `list`, `status`, `show`, `new` and `log`.
  `project new` and `project ls` create and list directories.
- Every write is a read-modify-write of one card file under an exclusive
  `flock` on `trailchart/<project>/.lock`, so two processes on one machine cannot
  interleave. The lock does not reach another machine: an edit made elsewhere is
  a git conflict, and resolving it is the arbitration. `.lock` is an empty file;
  ignore it in git.
- `owner` and `claimed_at` live in the front matter. `claimed_at` is written only
  while the card is `in_progress`, so a claim made three days ago is visibly
  three days old. `--as` is unauthenticated here: anyone who can write the file
  can claim to be anyone.
- There is no `version` in a file. `tt show` prints `v1` because it has no other
  number to print; leave `--version` out and read a git conflict, not a version,
  as the sign that someone moved the card. There is no rejection counter either:
  `reopens` prints 0, and the rejections are the commits that say so.
- Nothing expires on its own. There is no lease: `claim --lease` is accepted and
  ignored, `tt renew` refuses with "file mode has no leases" because there is no
  deadline to push out, and `tt settle` refuses for the same reason. A dead
  agent's claim stays until someone `release`s or `force-release`s it. That is
  why the claim instant is recorded.
- History is git's. `tt log <id>` runs `git log --follow` on the card file, and a
  directory that is not a git repository is told so in one sentence. There is no
  event log, so `tt events` refuses; `tt show` still opens with `created`.
- `tt new` takes the highest number in `cards/` plus one. Gaps are never filled:
  a missing number is a card that was removed, and reusing it would give two
  cards one history.
- `export`, `import`, `pull` and `push` need a board and a file on opposite
  sides; here they refuse, because the files are the board. `check --dir` still
  validates them.

## tokens

A token is a bearer credential: `--token` or `TT_TOKEN`. Server mode without one
refuses to run (exit 1); a token that is unknown or revoked gets exit 6.

- `--as` is a claim about who you are, not a permission. The server compares it
  with the token's identity and refuses a mismatch with 403 — exit 7. Omit `--as`
  and the CLI sends `TT_AGENT`.
- A human token spans every project and may run the human-only verbs: `verify`,
  `force-release`, `human-done`, `project new`, and all of `token`.
- An agent token is one agent. It cannot verify, force-release or administer
  tokens; the refusal is exit 7, not exit 4, because the verb exists and you are
  not allowed to run it.
- An agent token minted with `--project <slug>` is bound to that project: another
  project's card is refused on read and on write, exit 7, naming both projects.
  Mint without `--project` and it spans the board.
- The plaintext is shown once and stored as SHA-256. Keep it where your process
  can read it; never put it in a card, a commit or a log line.
- `tt token ls` prints handle, agent, scope, project, age, and live or revoked.
  The handle is the first 8 hex characters of the hash: an identifier, not a
  secret.
- `tt token revoke --id <handle>` revokes one token; `--agent <name>` revokes
  every live token that agent owns. Both need a human token.

Locally (`--db`, no `--server`) there is no authentication: `--as` is taken at
its word and `human` is just a name. Everything above is enforced by
`trailchartd`, so do not rely on a local board to catch a wrong identity.

## rules

1. Renew before the lease lapses. Long work gets a long `--lease` and a `renew`
   as you go; renewing is not progress, so it never counts as an attempt.
2. Release instead of disappearing. A card you abandon blocks the pool until a
   lease lapses; a release costs one verb.
3. Block with a reason when you need a human. `--on human` carries the exact
   question, and it is the one state the clock never reclaims.
4. Never report work as accepted when you only finished it. `done` is yours,
   `verify` is a human's, and `verified_at` is the only proof.
5. Never retry with a stale version. Exit 2 means someone moved the card: read it
   again and act on the version you just saw.
6. Pin `--event-id` when a call might have landed. The same id replays the stored
   result instead of applying the command twice.
7. Act only on cards you hold. `claim` is how you come to hold one; another
   agent's card is not yours to renew, release or finish.
8. Read before you write. `tt show` gives you the state and the version; `tt log`
   tells you how the card got there.
9. Put evidence in `--reason`: the command you ran, the test that failed, the
   decision you need. "Done" is not a reason.
10. Do not invent ids. `tt list` and `tt status` say what exists; a wrong id is
    exit 3, and creating a card to make a command work is how a board starts to
    lie.
