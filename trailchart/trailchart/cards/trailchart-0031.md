+++
id = "trailchart-0031"
title = "store/db.rs and state/machine.rs, split at the seam"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: store/db.rs is 891 lines and state/machine.rs is 813, both against a ~100 line target. db.rs holds the schema mapping, card reads and writes, the event log, tokens and now reviews; machine.rs holds the transition table, the per-verb arms, settle, the review rules and the invariants. Work: in the store, one module per aggregate - cards, events, tokens, reviews - with the connection and migration plumbing left where it is; in the machine, the transition table stays whole and each verb becomes a function the table calls, which is also what makes the table readable. The state crate must stay pure: no fs, no clock, now as a parameter, and that is already true, so the split must not introduce the first exception. Acceptance: both files under ~250 lines with one aggregate each; the transition table still one source of truth with the same 64 state pairs covered; the store's tests unchanged and green; and no new dependency, since this is a move and not a redesign.

## Decisions

From bf309a5 (refactor: the gate measures, the clones are owned, and the god modules are gone):

Cards 0034, 0035, 0031 and 0030, each gated before the next.
0034: the gate now runs cargo machete and cargo audit. Audit found a real advisory
(RUSTSEC-2026-0459) in libsqlite3-sys via rusqlite 0.37; it was fixed rather than silenced -
rusqlite 0.44, libsqlite3-sys 0.41, default features off to drop the wasm stack the crate
never uses. Coverage was measured honestly and then left out of the gate: 78.26% lines and
70.93% functions, 1018 lines nobody runs, listed per file in the run. Lowering the floor to
match would have turned the gate into decoration, so the floor stays at 100 and the number
stays a finding - which is what card 0034 said would hurt.
0035: redundant_clone and needless_pass_by_value on, nine hits fixed by fixing ownership
rather than allowed. .clone() went from 106 lines to 92; the difference between 104 and 106
is that the first number came from a grep I ran and the second from the lint's own count.
0031 and 0030: store/db.rs 891 to 53, state/machine.rs 813 to 132 with the transition table
whole, cli/mod.rs 1279 to 259 with the dispatch as a table and one module per verb family.
state is still pure - no fs, no clock - and no test asserted differently at the end than at
the start.
Verified: check.sh 0, e2e 0.
