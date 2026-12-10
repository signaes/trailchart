+++
id = "trailchart-0006"
title = "Seven places where the docs and the code disagree"
state = "idle"
created = "2026-12-10T22:33:33Z"
+++

Found while writing the agent manual, each one a claim in README or AGENTS.md that the code does not honour. Every entry is a decision: fix the doc or fix the code. 1) README block example passes --depends-on while --on human; the machine refuses with DependencyMismatch, exit 4. 2) AGENTS.md block example has no --reason, which is a required argument. 3) README says an agent may reopen only cards it holds; apply has no owner check on reopen, unblock, or block-from-idle. 4) README says the creation record names the token; locally create passes Actor::System, only the HTTP path records the identity. 5) README says check refuses acceptance predating completion; CardDoc::check has no such comparison. 6) tt import creates cards in the project the CLIENT is bound to, not the project directory it reads: a multi-project repo imported without --project puts everything in default. 7) a wholly missing token fails as usage (exit 1) before any request, not 6; verify on an accepted card is 4, listed nowhere.
