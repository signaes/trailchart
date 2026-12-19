+++
id = "trailchart-0015"
title = "A test compares bytes across two clock ticks"
state = "idle"
created = "2026-12-11T01:26:27Z"
+++

default_source::the_state_verb_table_holds_on_the_default_source runs tt twice and compares the resulting card files byte for byte. The runs write verified_at, created and claimed_at from the clock, so when they straddle a second boundary the bytes differ (52Z vs 53Z) and the test fails with no defect behind it - observed once in three gate runs. It is the worst kind of flake: it will fail on a stranger's machine in CI and teach them to distrust the suite. Resolution: compare what the test is actually about - the state and owner each verb produced, parsed from the front matter - and ignore the timestamps, or freeze them with a fixed now for both runs if the CLI can be made to accept one. Do not delete the assertion that the two sources agree: that is the property; the bytes are the implementation detail.

## Decisions

From 3cef238 (test(cli): the source table compares meaning, not wall-clock bytes (trailchart-0015)):

The test ran `tt` twice per cell and compared the card files byte for byte. Both runs
stamp `verified_at`, `created` and `claimed_at` from the clock, so when they straddled
a second boundary the bytes differed and it failed with no defect behind it — once in
three gate runs, and it would have failed on a stranger's machine in CI.
It now parses both files with CardDoc and compares the facts the verb is about: id,
title, state, owner, attempts, blocker, dependencies and body, with `claimed_at` and
`verified_at` reduced to presence — whether a claim or an acceptance exists is the
property; the instant is an implementation detail. One clock assertion survives on
purpose: both sources must hand back the fixture's `created` unchanged, so a verb that
restamped creation time still fails.
Both directions proven: 20 consecutive green runs on the final code, and a deliberate
divergence (the explicit path dropping `owner`) failed with `owner: Some("hermes")` vs
`owner: None` — naming the fact, not a byte offset.
The other byte comparisons in the file were audited rather than touched: they compare
read-only output over one untouched checkout, or one file against itself, where a byte
compare is the correct assertion. 163 tests, gate green, e2e ok.
