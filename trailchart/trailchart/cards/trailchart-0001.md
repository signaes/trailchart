+++
id = "trailchart-0001"
title = "Decide whether the event log is ever pruned"
state = "idle"
created = "2026-12-10T22:03:25Z"
+++

card_events is append-only and grows forever, one row per transition. The rows are tiny and the log is the product, so the default is to keep everything. Write that decision down, or add an opt-in prune that never removes the newest row of a card.

## Decisions

From 7394ec3 (chore(release): 0.2.0):

Breaking in the only way that matters to a board: the unnamed project is main, so its
card ids are main-0001 rather than default-0001. A database migrates itself; a
repository holding trailchart/default/ is a hand migration, which is why that is called
out rather than done.
