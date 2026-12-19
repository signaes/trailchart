+++
id = "trailchart-0002"
title = "push drops the dependency of a blocked card"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-10T22:03:25Z"
+++

CardDoc carries depends_on as a list, Command::block takes one dependency id, and reconcile::park passes None, so a file that says blocked on dependency loses the id on the way to the board. Carry it through, and decide what to do when the file names more than one.

## Decisions

From a096382 (chore(board): the repository keeps its own board):

trailchart/trailchart/ is this project's own board: the deferred items — log
retention, push dependencies, token scoping, verify's actor, per-token revocation —
as files, in the project that owns them, next to the code they describe.
trailchart-0002 is already `done`: `tt pull` wrote the state the board holds, which
is the loop working on itself.
A repository board is not a mirror: this directory owns a subset of the project's
cards, and `pull` updates what it finds without inventing anything.
