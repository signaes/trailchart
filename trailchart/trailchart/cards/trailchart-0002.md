+++
id = "trailchart-0002"
title = "push drops the dependency of a blocked card"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-10T22:03:25Z"
+++

CardDoc carries depends_on as a list, Command::block takes one dependency id, and reconcile::park passes None, so a file that says blocked on dependency loses the id on the way to the board. Carry it through, and decide what to do when the file names more than one.
