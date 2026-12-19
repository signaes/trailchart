+++
id = "trailchart-0011"
title = "Release door: license, metadata, a versioned manifest, and a way to run the server"
state = "idle"
created = "2026-12-11T00:50:25Z"
+++

What a stranger needs before this can be announced, in order. 1 LICENSE: MIT is declared in Cargo.toml and no file exists, which reads as all rights reserved. 2 Crate metadata: description, repository, keywords, categories, readme - without them cargo publish refuses and the crates page is blank. 3 board.toml gains version = 1: the format is about to be someone else's data and it must say which format it is before there is a v2; the writer emits it, check refuses anything else, golden bytes updated. 4 A Dockerfile and a compose file for trailchartd, because deploy/ is a personal rsync script pointed at one VPS. 5 A one-screen quickstart: three commands locally (the files), five for the server, and where the exit-code table lives. 6 The agent snippet: a copy-pasteable block teaching the six verbs, the lease and --event-id, so a user can hand it to their agent; the skills/ directory already holds the long form. 7 The publish decision: binaries-only or reserve the crates.io name (it is free), Forgejo as source of truth with a GitHub mirror.

## Decisions

From c4dd996 (feat(release): the door a stranger walks through (trailchart-0011)):

Six things that had to exist before this could be announced, none of them
interesting and all of them blocking.
LICENSE: MIT, finally a file. `license = "MIT"` in a manifest with no LICENSE is
read as all rights reserved, which is the opposite of the intent.
Crate metadata: description, repository, homepage, keywords, categories and
readme on the workspace, inherited by all five crates, each with its own one-line
description. Without them `cargo publish` refuses and the crates page is blank.
The manifest says which format it is. `board.toml` now opens with `version = 1`,
the writer emits it, and parse refuses a manifest with no version or an unknown
one, naming the version this build understands. A format that cannot state its own
version can only be migrated by guessing, and this file is about to live in other
people's repositories.
Docker: a multi-stage image (rust:1-slim-bookworm pinned to the runtime's Debian
release after a real GLIBC failure) running non-root with a /data volume, plus a
compose file that publishes only on 127.0.0.1 and documents minting the human token
first — a project is a human act, so an agent token gets 403/exit 7 there and the
quickstart must say so. Built and exercised end to end: health 200, tokens minted
inside the volume, human created a project, agent claimed and finished a card.
README: a one-screen Quickstart that starts with `tt new` (the default is files now,
not `tt init`), the server route in five commands, a pointer to the exit-code table
and to `tt man`/skills, and a paste block a user can hand to their agent.
163 tests (was 155), gate green, e2e ok — re-run by the parent.
