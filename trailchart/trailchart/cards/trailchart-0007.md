+++
id = "trailchart-0007"
title = "tt man prints the manual from the binary"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-10T22:39:47Z"
+++

An agent that holds only the executable needs the contract: lifecycle, verbs, states, errors, the log, the file workflow, tokens and the rules. The text is compiled in with include_str!, so it cannot describe a different build; the subcommand answers before any backend is opened, so it works on a machine that never ran tt init; two guards fail the build when a subcommand or an exit code has no line.

## Decisions

From 5d3d026 (feat(cli): `tt man` prints the contract from the binary (trailchart-0007)):

An agent may hold nothing but the executable: no repository, no README, no
network. `tt man` prints the manual — lifecycle, verbs, states, errors, log, files,
tokens, rules — and `tt man errors` prints one section, naming the real ones when
given a slug that does not exist.
Two properties matter more than the text:
- It cannot describe a different build. The manual is `include_str!`'d, so it is
  compiled in and the binary that prints it is the binary it describes.
- It opens nothing. The subcommand is answered before any backend is constructed,
  so `tt man` works on a machine that has never run `tt init` — e2e proves it with
  TT_DB pointing at a path that does not exist and no server, no token.
The guards are the point: every subcommand the CLI grows must appear in
`manual.md`, and every exit code 0–7 must have its row, or the build fails. A verb
an agent cannot look up is a verb it will get wrong at 2am.
Also proves the loop end to end on itself: the card was created, claimed, finished
and pulled back into trailchart/trailchart/cards/ by the tool it describes.
124 tests (was 119), gate green, e2e ok.
