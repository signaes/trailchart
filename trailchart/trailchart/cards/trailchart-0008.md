+++
id = "trailchart-0008"
title = "Files are the default source; the database is opt-in"
state = "idle"
created = "2026-12-10T23:42:39Z"
+++

DECISION: with no --db and no --server, tt reads and writes trailchart/<project>/ in the repository. The SQLite board becomes the opt-in coordination mode: leases that expire, tokens whose identity is enforced, an event log nobody can edit. The source is CHOSEN by flag, never inferred: files by default, --db for a database, TT_SERVER for a remote board. Because nothing is guessed there is no both-exist refusal to build. PHASE 1 (this card): a Backend implementation over the repo files, reachable only with --source files, so the default flip ships separately once it is proven. It owes: claim/release/block/unblock/done/reopen/verify/human-done as read-modify-write under flock on trailchart/<project>/.lock; claimed_at and owner in the front matter; no version and no lease expiry (git conflict is the arbitration, a stale claim is a visible timestamp, tt take --reclaim is the explicit act); status/list/show computed from files; log from git log --follow; tt new allocating the next number by scanning the directory. What it cannot promise must be in the manual: --as is unauthenticated, nothing expires on its own, and the history is git's.

## Decisions

From 5a991ce (feat(cli): a file-backed source, behind an explicit flag (trailchart-0008, phase 1)):

`--source files` (or TT_SOURCE=files) reads and writes `trailchart/<project>/cards/`
as the board: no database, no server. The default is deliberately unchanged — a
half-built file backend must never be what decides where claims live.
Legality is delegated to `trailchart_state::apply`, so file mode cannot accept an
edge the machine forbids: one truth for transitions, two places to persist them.
Every write is a read-modify-write of a single card file under an exclusive `flock`
on `trailchart/<project>/.lock`, and the card is re-read after the lock is taken —
otherwise two agents on one machine race and both win, which a two-process test
proves by losing.
`CardDoc` gains `claimed_at` (in_progress only). No `version` was invented: a git
conflict is the arbitration here, and the manual now says so, along with what this
mode cannot promise — `--as` is unauthenticated, nothing expires on its own, the
history is git's, and there are no tokens, no event log and no leases. `settle`,
`renew` and `events` refuse in one sentence rather than pretending.
`new` allocates the highest number in the directory + 1 under the lock, never
filling a gap; `log` is `git log --follow` on the card file, or one sentence when
the directory is not a repository.
Guard proven by breaking it: allowing a second claim of an in_progress card failed
the state×verb table and the race test (2 winners); reverted, both green.
144 tests (was 124), gate green, e2e ok — both re-run by the parent, not taken on
the child's word.
