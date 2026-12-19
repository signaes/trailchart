+++
id = "trailchart-0030"
title = "cli/mod.rs is nine files wearing one name"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: cli/mod.rs is 1279 lines against a ~100 line target, and it holds the dispatch, the card verbs, the project verbs, the token verbs, the file-mode verbs, the accept/audit aggregation, the reconciliation glue with push, plus helpers like init_board, with_time_created and require_repo. Nothing here is one idea. Work: split at the seams the verbs already draw - one module per verb family, the dispatch left in mod.rs reading as a table of who does what. GEN-11 is explicit that the target is not a gate, so the test is not line count: a module that cannot be described in its first sentence is the seam to find. Move the tests beside their module, since the file is where nobody wants to read them. Acceptance: no module in cli/ over ~250 lines except the dispatch, which is a list; the boundary script still green; the gate and e2e untouched in behaviour, proven by them passing with no test changed; and the commit naming each seam, because a split that has to be explained twice was not a seam.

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
