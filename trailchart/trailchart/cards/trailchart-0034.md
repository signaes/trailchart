+++
id = "trailchart-0034"
title = "The gate measures what the principles promise"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: check.sh runs leaks, boundary, fmt, clippy and the tests twice - and nothing else. The principles ask for more than a suite: a coverage floor of 100 percent with 99.8 as the floor (GEN-19, RUST-15), a size gate where one is wanted (RUST-09), and supply chain hygiene - cargo audit, cargo machete, cargo tree --duplicates (RUST-13). None of the four is in the gate, so the claim that the repository follows its principles is currently unmeasured. Work: add llvm-cov with the two fail-under flags, which is the one that will hurt, because it will name the code nobody ran; add machete and audit, with a written reason for any advisory silenced; decide whether the size gate is the line count of GEN-11 or something sharper, and if it is nothing, say so rather than leaving it implied. Acceptance: the gate fails when coverage drops below the floor, when a dependency is unused, or when an advisory is open without a written reason; the CI runs the same script unchanged; and the coverage report names its exclusions, since an exclusion without a reason is a test nobody wrote.
