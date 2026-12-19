+++
id = "trailchart-0035"
title = "One hundred and four clones, and which of them own something"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: src carries 104 clone calls. RUST-12 is blunt about why that is a smell rather than a style preference: a clone is how the borrow checker is satisfied without deciding who owns the value, and over-cloning fakes a garbage collector. Some of the 104 are real - a second owner that outlives the borrow, a value crossing a thread - and the work is to tell those from the ones that exist because a function took a reference it could have taken by value, or returned a borrow it could have owned. Work: enable clippy::pedantic's needless_pass_by_value and redundant_clone for the crate, triage what fires, and treat each as a question about ownership rather than a lint to silence. The interesting ones will be at the boundaries: the backend trait returns owned values, the reconciler takes snapshots, and the file writer clones what it serialises. Acceptance: the lint enabled with zero outstanding hits or a written reason per exception; the 104 becomes a number somebody can defend; no API change forced by the exercise, since a clone removed by widening a lifetime is a better answer than one removed by making a caller own a value.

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
