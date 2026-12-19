+++
id = "trailchart-0006"
title = "Seven places where the docs and the code disagree"
state = "idle"
created = "2026-12-10T22:33:33Z"
+++

Found while writing the agent manual, each one a claim in README or AGENTS.md that the code does not honour. Every entry is a decision: fix the doc or fix the code. 1) README block example passes --depends-on while --on human; the machine refuses with DependencyMismatch, exit 4. 2) AGENTS.md block example has no --reason, which is a required argument. 3) README says an agent may reopen only cards it holds; apply has no owner check on reopen, unblock, or block-from-idle. 4) README says the creation record names the token; locally create passes Actor::System, only the HTTP path records the identity. 5) README says check refuses acceptance predating completion; CardDoc::check has no such comparison. 6) tt import creates cards in the project the CLIENT is bound to, not the project directory it reads: a multi-project repo imported without --project puts everything in default. 7) a wholly missing token fails as usage (exit 1) before any request, not 6; verify on an accepted card is 4, listed nowhere.

## Decisions

From 0a8a390 (fix(docs,protocol,cli): the seven places the docs and the code disagreed (trailchart-0006)):

Two were bugs, three were docs that promised more than the code did, and one was
an example that fails on first use.
Code: `CardDoc::check` now refuses an acceptance that predates the card, naming both
instants — the invariant the README had been promising since the file format
landed. And `tt import` files each card into the project of the directory it reads
instead of the project the client is bound to, which silently dumped a multi-project
repository into `default`; `--project` may now only narrow to a project the
directory actually holds, and a card whose id prefix contradicts its directory is
refused rather than filed under a lying project. `pull` and `push` follow the same
rule. Both fixes were proven to bite: removing them failed the new tests with
exactly the reported symptoms (0 problems reported; cards landing in `default`).
Docs: the block example no longer passes `--depends-on` with a human blocker (it
exits 4 — an instruction that cannot run), the actor table says what the owner gate
really is and names the three deliberate exceptions (`reopen`, `unblock`, `block`
from `idle` — none can be owner-gated, because nobody holds the card), the creation
record says token-over-HTTP versus `system` locally, and the exit-code table
separates a missing token (1, no request) from an unknown one (6, server refused).
`manual.md` was audited against the binary rather than assumed: four of the seven
were already right there, the import rule was wrong and is fixed.
148 tests (was 144), gate green, e2e ok — re-run by the parent. AGENTS.md still
needs its one-line `--reason` fix, which is a protected file and waits for a
present user.
