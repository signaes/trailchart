+++
id = "trailchart-0013"
title = "AGENTS.md describes modules, not crates, once the merge lands"
state = "idle"
created = "2026-12-11T01:21:48Z"
+++

Sequenced after trailchart-0012: the moment the five crates become one, the Layout section of AGENTS.md is wrong in every line - it tables five crates and cites a boundary script that asks cargo tree a question cargo can no longer answer. It must say: one crate with five modules, the layering (state uses nothing in the crate, protocol uses state, store uses state and protocol, cli and server use store and never each other), the rewritten check-boundary.sh that greps module imports, and the rule that keeps the sibling constraint in place so the server could still move out later. Protected file: applied by the parent with approval, not by a child. Also update the same table wherever README repeats it.
