+++
id = "trailchart-0020"
title = "The boundary check parses instead of greps"
state = "idle"
created = "2026-12-11T13:58:35Z"
+++

scripts/check-boundary.sh is 75 lines of grep standing in for an invariant the type system cannot express across modules: cli and server are siblings and neither imports the other. Grep can be fooled in both directions - a use crate::server line inside a comment or a string is a false positive, and a grouped import is easy to miss - so the rule it enforces is approximately the rule we mean. A parser makes it exactly the rule we mean: read each module file, collect its use paths, and ask whether any path starts with a forbidden module, which is a question a syntax tree answers and a regular expression guesses at. Decide the mechanism first, and write it down before choosing it: a small hand-rolled scanner over use statements, or syn as a dev dependency in an xtask crate. The second is correct by construction and costs a dependency that never ships; the first costs nothing and can be wrong in new ways. Acceptance: the same rule, expressed once, with tests in both directions - a comment that mentions the forbidden module must not fail, and a real grouped import must; the shell script deleted; the message naming the file, the line and the forbidden path.
