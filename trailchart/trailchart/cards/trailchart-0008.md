+++
id = "trailchart-0008"
title = "Files are the default source; the database is opt-in"
state = "idle"
created = "2026-12-10T23:42:39Z"
+++

DECISION: with no --db and no --server, tt reads and writes trailchart/<project>/ in the repository. The SQLite board becomes the opt-in coordination mode: leases that expire, tokens whose identity is enforced, an event log nobody can edit. The source is CHOSEN by flag, never inferred: files by default, --db for a database, TT_SERVER for a remote board. Because nothing is guessed there is no both-exist refusal to build. PHASE 1 (this card): a Backend implementation over the repo files, reachable only with --source files, so the default flip ships separately once it is proven. It owes: claim/release/block/unblock/done/reopen/verify/human-done as read-modify-write under flock on trailchart/<project>/.lock; claimed_at and owner in the front matter; no version and no lease expiry (git conflict is the arbitration, a stale claim is a visible timestamp, tt take --reclaim is the explicit act); status/list/show computed from files; log from git log --follow; tt new allocating the next number by scanning the directory. What it cannot promise must be in the manual: --as is unauthenticated, nothing expires on its own, and the history is git's.
