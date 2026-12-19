# trailchart — manual for agents

You coordinate work through a board. A card is one unit of work. The machine
decides the states; you run verbs and read what comes back. There is no field to
set and no record to edit.

Configure once per session; `tt doctor` prints how the CLI resolved it:

```sh
export TT_SERVER=https://<your-domain>       # a server; omit and tt uses trailchart/ here
export TT_TOKEN=tt_...                       # your token, shown once when minted
export TT_AGENT=hermes                       # your name: what --as defaults to
export TT_PROJECT=demo                       # optional: pin one project
```

With none of `TT_SERVER` or `TT_DB` set, the board is this repository's own card
files: `trailchart/<project>/cards/`. `TT_DB` names a SQLite database instead,
and an explicit `--source` decides either way — see `verbs` for the table.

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

A review is an annotation on a `done` card, not a fifth state. `review <id>
--as <agent> --evidence "<what was run; what was read; what was not checked>"`
records who read the card, when, and which version; the card stays `done` and
its version does not move. The reviewer must not be the card's owner, and any
later transition voids the review. `review --reject --reason <why>` is a real
transition: it sends the card back to `in_progress` with that reason recorded
on a `reopened` event.

## verbs

These flags work on every verb: `--source files|db`, `--db <path>`,
`--server <url>`, `--token <t>`, `-p/--project <slug>`, `--json`, `--event-id
<id>`. Each reads an environment variable too: `TT_SOURCE`, `TT_DB`,
`TT_SERVER`, `TT_TOKEN`, `TT_PROJECT`, `TT_EVENT_ID`.

Where the board lives is decided once and never guessed:

| `--source` | `--db` | `--server` | Source |
|---|---|---|---|
| — | — | — | this repository's files: `trailchart/<project>/` |
| — | set | — | that SQLite database |
| — | — | set | that server |
| — | set | set | the server: a token only ever travels there |
| `files` | — | — | this repository's files |
| `db` | set or — | — | a database: `--db`, else the default path |

An explicit `--source` that contradicts `--db` or `--server` is exit 1 naming
both, never a silent winner. Nothing is inferred from the working tree: export
`TT_DB` in a checkout and `tt` uses that database even though `trailchart/` sits
right there. `tt doctor` prints what was resolved. The file board is the
default, so a repository with cards needs no flags at all — and the rest of this
manual applies unchanged, except where `files` says a verb has no meaning there.

`--version` is optional everywhere. Leave it out and the CLI reads the card and
uses the version it just saw. Pass the version from `tt show` when the board must
prove you acted on what you read.

| Verb | Flags | What it does |
|---|---|---|
| `status` | — | The board, bucketed by where it needs you. |
| `take` | `--as` `--lease` | Reclaim lapses, claim the longest-idle card. `--as` is required here. |
| `take --reclaim <age>` | `--reason` | File mode only: force-release every claim older than `<age>`, claim nothing. |
| `claim <id>` | `--as` `--lease` `--version` | `idle -> in_progress`; `attempts` +1. |
| `renew <id>` | `--as` `--lease` `--version` | Push your lease out; nothing else moves. |
| `release <id>` | `--as` `--reason` `--version` | Hand it back to the pool. |
| `block <id>` | `--on` `--reason` `--depends-on` `--as` `--version` | Park it; name the blocker. |
| `unblock <id>` | `--as` `--version` | Clear the block; the card is `idle` again. |
| `done <id>` | `--as` `--reason` `--version` | Finish; it now awaits verification. |
| `reopen <id>` | `--as` `--reason` `--version` | Reject finished work; `reopens` +1. |
| `review <id>` | `--as` `--evidence` `--reject` `--reason` `--version` | Annotate a done card with review evidence, or reject it to `in_progress`. |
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
- `--as` is required on `take` (unless `--reclaim` is given), `claim`, `renew`,
  `release`, `done`; it defaults to `human` on `block`, `unblock`, `reopen`; it
  does not exist on `verify`, `force-release` or `human-done`, which always act as
  the human.
- `--reclaim` takes an age (`30m`, `12h`, `7d`, `2026-12-01`) and is file mode
  only: a database expires a lease on its own. It claims nothing, so it is not
  combined with `--as`; run `tt take --as <agent>` after it. `--reason` is only
  meaningful with it.
- `--reason` is mandatory on `block`, `reopen`, `force-release` and
  `review --reject`, and refused when empty; whitespace counts as empty.
  `--evidence` is mandatory on `review` unless `--reject` is given. Elsewhere a
  reason is optional but recorded.
- `--on` is `human`, `dependency` or `self`. `--depends-on` is required exactly
  with `dependency`, and refused with the other two.
- `--limit` defaults to 50; `0` means every record.
- `force-release` takes no `--version`: it reads the card and exits 2 if the card
  moved before the write.
- `show --events 0` prints the card with no history.

Other verbs: `add <id> [--title] [--body]` creates a card with an id you choose;
`init` creates `trailchart/<project>/` in the working directory — or the local
database when one was asked for — and inside a git work tree installs the
commit-msg hook unless `--no-hooks`; `project new <slug> [--title]` needs an
unbound token (a project-bound one is refused, exit 7) while `project ls` is open
to every token; `hook commit-msg <file>` checks a commit message for a `Card:`
trailer; `hooks install|status|uninstall` manage `.githooks/commit-msg`;
`why <path>[:line]` and `explain <rev>` read the chain back - blame or rev, the
`Card:` trailer, then the card file with its `## Decisions` and
`## Done evidence` sections; `doctor` prints the resolved target, the hook
state and card counts.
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
rather than assuming your lease is alive. A file board has neither a lease nor a
clock, so the same situation is cleared by `tt take --reclaim <age>`; see
`files`.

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

- Exit 1 is your typo: unknown flag, unknown state name, bad `--since`, a bad
  `--reclaim` age, malformed `--as`, server mode with no `--token` at all, an
  explicit `--source` that contradicts `--db` or `--server`, or `--reclaim`
  against a database or a server (leases expire there on their own).
- Exit 2 names both versions (`you had version 4, it is 6`). Re-read with
  `tt show` and retry with the version you just read. Never retry the stale one.
- Exit 3 also covers an unknown project slug and an unknown token handle. A
  project is never created implicitly; a typo must not fork the board.
- Exit 4 covers `done` on an `idle` card, `claim` on a live one, `claim --as
  human`, an empty `--reason`, `--depends-on` with `--on human`, a second
  `verify`, and a `check` or `push` that found problems. In file mode it also
  covers `export`/`import` (there is nothing to copy), `renew`, `settle`,
  `events`, `init` and the token verbs (that board has no lease, log, database or
  token). Repeating it changes nothing; the state is the answer.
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
  clock and no identity to enforce, so nothing of it enters a repository; a file
  board keeps none at all, and `tt log` there is `git log --follow`.
- Creation is a recorded event: kind `created`, version 0, actor = the identity
  that asked (the token, over a server; `system` on a local board). On a board
  migrated from an older schema the row is synthesized at read time, with actor
  `-` and no `#seq`. A review annotation is a recorded event too: kind
  `reviewed`, the card's version unchanged, with the evidence as its reason; a
  rejection records `reopened` with the reviewer's reason.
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
    board.toml            # version = 1, slug = "demo", title
    cards/
      demo-0001.md
```

`board.toml` carries `version`, `slug`, `title` and an optional `description`.
`version` is the file format version, `1` today; a manifest without one, or with
one this build does not understand, is refused with the version it does
understand. The directory name and the slug must agree, and cards in it are named
`<slug>-<number>`. A card file is `+++`-fenced TOML front matter, then markdown:

```text
+++
id = "demo-0007"
title = "Fold the 404 message into the protocol crate"
state = "idle"
created = "2026-12-10T11:00:00Z"
+++

The remote backend prints the message twice.
```

The file carries intent — what this repository needs — and the board carries
truth — who holds the card, how many attempts it took, whether it was accepted —
*when the board is a database or a server*. There, `state` in the file means
"ready", not "unclaimed", and `pull` overwrites it with the board's, so a pull
followed by a push sends nothing. On the default source (no `--db`, no
`--server`, see `verbs`) there is no second side: the file is the board, and
every verb edits it in place.

| Verb | On a database or a server | On the default source (the files) |
|---|---|---|
| `export` | Needs `--project`; writes its cards. | Refuses: the files are already the board; use `new`. |
| `new` | Next number, board and file. | Next number, the file only. |
| `import` | Only cards the board has never seen. | Refuses: the files are already the board; use `new`. |
| `pull` | Board to files; existing files only. | No-op that says so: nothing is derived on either side. |
| `push` | One legal command per card; exit 4 on the rest. | No-op that says so, for the same reason. |
| `check` | Manifests and cards; exit 4 on problems. | Unchanged. |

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
  structural, so an agent token gets 403 there, exactly as on `project new`. On
  the default source it only writes the file; there is no board to create it on.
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

### The files as the board (the default)

With neither `--db` nor `--server` — and again when you ask for it with
`--source files` or `TT_SOURCE=files` — `tt` reads and writes
`trailchart/<project>/cards/` directly: no database, no server, no token. The
precedence table is in `verbs`; the rule that matters is that nothing is
inferred, so an exported `TT_DB` still means that database even inside a
checkout. A verb that has no meaning without a second side refuses instead of
pretending, and the refusal names the mode.

- The same verbs work: `claim`, `release`, `done`, `reopen`, `block`, `unblock`,
  `verify`, `human-done`, `review`, `take`, `list`, `status`, `show`, `new` and
  `log`. `project new` and `project ls` create and list directories.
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
- Nothing expires on its own, because there is no clock. `claim --lease` is
  accepted and ignored; `tt renew` and `tt settle` refuse with "file mode has no
  leases"; `tt events` refuses with "file mode keeps no event log"; and the token
  verbs refuse with "file mode has no tokens". Each message says which mode it is
  and what to use instead.
- A stale claim is an explicit act: `tt take --reclaim <age>` force-releases
  every claim whose `claimed_at` is older than `<age>` and claims nothing, and
  `tt force-release <id> --reason <why>` clears one you can name. `--reclaim`
  prints one line per card with the age of the claim it cleared and the `--reason`
  you gave — that text is your record, because a card file keeps no event log, so
  put it in the commit. A card held without a `claimed_at` cannot be shown to be
  stale and is left alone.
- History is git's. `tt log <id>` runs `git log --follow` on the card file, and a
  directory that is not a git repository is told so in one sentence. `tt show`
  still opens with `created`.
- `tt new` takes the highest number in `cards/` plus one. Gaps are never filled:
  a missing number is a card that was removed, and reusing it would give two
  cards one history.
- `export` and `import` refuse (exit 4): a repository already is the board, so
  there is nothing to copy in either direction. Use `tt new` to add a card and
  `tt check` to validate them. `pull` and `push` are no-ops that say so, so a
  script that ends every edit with `tt push` keeps working and never claims to
  have sent anything.

### The commit hook and the `Card:` trailer

A commit names the card it serves in its trailer block — the last paragraph of
the message, `Key: value` lines that git itself can read
(`git log --format='%(trailers:key=Card)'`):

```text
fix(board): claim keeps the dependency

Card: demo-0007
```

`tt hooks install` writes `.githooks/commit-msg` — a shim that execs
`tt hook commit-msg "$1"` — and points `core.hooksPath` at `.githooks`. `tt init`
does the same inside a git work tree unless `--no-hooks` is given. A
`core.hooksPath` another manager already owns (husky, lefthook, the pre-commit
framework) is a conflict: it is named and left alone, never overwritten.
`tt hooks status` prints one of `installed (.githooks/commit-msg)`,
`not installed`, `conflict: <where>`, `not a git repository`;
`tt hooks uninstall` removes only what tt installed.

`tt hook commit-msg <file>` refuses (exit 4, every problem reported at once) a
message with no `Card:` trailer, a `Card:` naming a card file that does not
exist under `trailchart/<project>/cards/`, or `Card: none` without a
`Why-not: <one line>`. `Card:` may repeat, one per card the commit serves.
Outside a `trailchart/` tree the hook exits 0 so a commit elsewhere is never
blocked. The shim looks for `tt` on PATH and then in `~/.local/bin`, and passes
the commit through with a warning when neither resolves — a GUI editor's thin
PATH must not stop every commit on the machine.

## tokens

A token is a bearer credential: `--token` or `TT_TOKEN`. Server mode without one
refuses to run (exit 1); a token that is unknown or revoked gets exit 6.

- `--as` is a claim about who you are, not a permission. The server compares it
  with the token's identity and refuses a mismatch with 403 — exit 7. Omit `--as`
  and the CLI sends `TT_AGENT`.
- A human token spans every project and may run the human-only verbs: `verify`,
  `force-release`, `human-done`, and all of `token`.
- An unbound token, agent or human, may create a project (`project new`, and
  `new` in files mode); a project-bound token is refused, exit 7.
- An agent token is one agent. It cannot verify, force-release or administer
  tokens; the refusal is exit 7, not exit 4, because the verb exists and you are
  not allowed to run it. An agent token may `review` a done card; a human token
  accepts work with `verify` instead.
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
`trailchartd`, so do not rely on a local board to catch a wrong identity. On the
default source there are no tokens at all, and the `token` verbs refuse: nothing
there could enforce one.

## rules

1. Renew before the lease lapses. Long work gets a long `--lease` and a `renew`
   as you go; renewing is not progress, so it never counts as an attempt. A file
   board has no lease to renew: read `claimed_at` in `tt show` instead.
2. Release instead of disappearing. A card you abandon blocks the pool until a
   lease lapses; a release costs one verb. On a file board nothing lapses on its
   own — your claim stays forever until you `release` it or a human runs
   `tt take --reclaim <age>`.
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
## accept

`tt accept` takes every card that is `done` **and carries a current review** -
never an unreviewed one, never one that a transition moved past the reviewed
version - and accepts them in one pass. It prints the list and stops unless
`--yes` is given, because an action that touches many cards should be seen
before it happens.

`--older-than 12h` keeps an approval from being accepted the second it lands.
`--reviewed-by <agent>` accepts one reviewer's batch without trusting another's.
Human only: an agent token gets the same 403 that `verify` gives it.

## audit

`tt audit` prints, per reviewer, how many cards they reviewed, how many were
accepted and how many are waiting. It is a **snapshot, not a rate**: a review a
later transition voided was cleared from the card, so the history that would make
a ratio lives in the event log, which file boards do not have. An acceptance
consumes the review and keeps it as provenance, so an accepted card still names
the reviewer a human leaned on.

10. Do not invent ids. `tt list` and `tt status` say what exists; a wrong id is
    exit 3, and creating a card to make a command work is how a board starts to
    lie.
