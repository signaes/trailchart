+++
id = "trailchart-0011"
title = "Release door: license, metadata, a versioned manifest, and a way to run the server"
state = "idle"
created = "2026-12-11T00:50:25Z"
+++

What a stranger needs before this can be announced, in order. 1 LICENSE: MIT is declared in Cargo.toml and no file exists, which reads as all rights reserved. 2 Crate metadata: description, repository, keywords, categories, readme - without them cargo publish refuses and the crates page is blank. 3 board.toml gains version = 1: the format is about to be someone else's data and it must say which format it is before there is a v2; the writer emits it, check refuses anything else, golden bytes updated. 4 A Dockerfile and a compose file for trailchartd, because deploy/ is a personal rsync script pointed at one VPS. 5 A one-screen quickstart: three commands locally (the files), five for the server, and where the exit-code table lives. 6 The agent snippet: a copy-pasteable block teaching the six verbs, the lease and --event-id, so a user can hand it to their agent; the skills/ directory already holds the long form. 7 The publish decision: binaries-only or reserve the crates.io name (it is free), Forgejo as source of truth with a GitHub mirror.
