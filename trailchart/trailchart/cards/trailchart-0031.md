+++
id = "trailchart-0031"
title = "store/db.rs and state/machine.rs, split at the seam"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: store/db.rs is 891 lines and state/machine.rs is 813, both against a ~100 line target. db.rs holds the schema mapping, card reads and writes, the event log, tokens and now reviews; machine.rs holds the transition table, the per-verb arms, settle, the review rules and the invariants. Work: in the store, one module per aggregate - cards, events, tokens, reviews - with the connection and migration plumbing left where it is; in the machine, the transition table stays whole and each verb becomes a function the table calls, which is also what makes the table readable. The state crate must stay pure: no fs, no clock, now as a parameter, and that is already true, so the split must not introduce the first exception. Acceptance: both files under ~250 lines with one aggregate each; the transition table still one source of truth with the same 64 state pairs covered; the store's tests unchanged and green; and no new dependency, since this is a move and not a redesign.
