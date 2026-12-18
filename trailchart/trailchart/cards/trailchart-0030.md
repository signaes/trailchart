+++
id = "trailchart-0030"
title = "cli/mod.rs is nine files wearing one name"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: cli/mod.rs is 1279 lines against a ~100 line target, and it holds the dispatch, the card verbs, the project verbs, the token verbs, the file-mode verbs, the accept/audit aggregation, the reconciliation glue with push, plus helpers like init_board, with_time_created and require_repo. Nothing here is one idea. Work: split at the seams the verbs already draw - one module per verb family, the dispatch left in mod.rs reading as a table of who does what. GEN-11 is explicit that the target is not a gate, so the test is not line count: a module that cannot be described in its first sentence is the seam to find. Move the tests beside their module, since the file is where nobody wants to read them. Acceptance: no module in cli/ over ~250 lines except the dispatch, which is a list; the boundary script still green; the gate and e2e untouched in behaviour, proven by them passing with no test changed; and the commit naming each seam, because a split that has to be explained twice was not a seam.
