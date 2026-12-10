+++
id = "trailchart-0001"
title = "Decide whether the event log is ever pruned"
state = "idle"
created = "2026-12-10T22:03:25Z"
+++

card_events is append-only and grows forever, one row per transition. The rows are tiny and the log is the product, so the default is to keep everything. Write that decision down, or add an opt-in prune that never removes the newest row of a card.
