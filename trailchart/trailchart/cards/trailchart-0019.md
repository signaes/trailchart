+++
id = "trailchart-0019"
title = "The e2e harness becomes a program"
state = "idle"
created = "2026-12-11T13:58:35Z"
+++

scripts/e2e.sh is 453 lines and it has cost us three debugging rounds that were never product bugs: grep -q closing a pipe and turning a pass into a SIGPIPE failure, a pattern containing embedded quotes that silently never matched, and a pattern starting with a dash read as an option. Each one taught a rule that a language would have prevented. The harness spawns the real binaries, mints a real token, drives real HTTP, and asserts on what comes back; that is the part worth keeping and the part a rewrite usually ruins. Constraints: it must keep spawning the real trailchart and trailchartd against a real server on a real port, never calling the code in process, because an in-process harness tests the model and stops testing the boundary, which is the only thing e2e is for. It must reuse the crate's own types for assertions: parse the JSON into CardView and compare values, instead of grepping stdout for a substring, so a failure says what diverged rather than printing got: {. It must be able to run one scenario by name, because today a single case means the whole suite. Acceptance: every scenario ported with the same coverage, the shell script deleted rather than kept as a fallback, since two harnesses drift and the one nobody runs is the one that lies; cargo xtask e2e as the entry point; and the three quoting bugs above become ordinary assertions that cannot recur.
