+++
id = "trailchart-0015"
title = "A test compares bytes across two clock ticks"
state = "idle"
created = "2026-12-11T01:26:27Z"
+++

default_source::the_state_verb_table_holds_on_the_default_source runs tt twice and compares the resulting card files byte for byte. The runs write verified_at, created and claimed_at from the clock, so when they straddle a second boundary the bytes differ (52Z vs 53Z) and the test fails with no defect behind it - observed once in three gate runs. It is the worst kind of flake: it will fail on a stranger's machine in CI and teach them to distrust the suite. Resolution: compare what the test is actually about - the state and owner each verb produced, parsed from the front matter - and ignore the timestamps, or freeze them with a fixed now for both runs if the CLI can be made to accept one. Do not delete the assertion that the two sources agree: that is the property; the bytes are the implementation detail.
