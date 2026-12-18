+++
id = "trailchart-0029"
title = "The crate opens with its lints"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: nothing in lib.rs or the two bins declares forbid(unsafe_code), deny(missing_docs) or deny(clippy::unwrap_used), and src carries 26 unwrap/expect calls outside tests. The principles ask for all three lints (RUST-04, RUST-08, RUST-10) and the absence is not a style gap: the compiler is the only reviewer that reads every line. Work: add forbid(unsafe_code) to the crate root; add deny(missing_docs) and document what is actually public, which is most of state, protocol and store; add deny(clippy::unwrap_used) and triage the 26 - each is either a parse that should return an error or an invariant violation that keeps its panic with a written reason, and the override carries the comment the principle asks for. Acceptance: the three lints in the crate root; every remaining unwrap/expect either gone or annotated with why it cannot happen; clippy silent in both feature sets; and the count of overrides recorded in the commit, because a number that only goes up means nobody is reading them.
