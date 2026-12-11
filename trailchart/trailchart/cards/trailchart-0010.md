+++
id = "trailchart-0010"
title = "Phase 2: files become the source when no source is chosen"
state = "idle"
created = "2026-12-11T00:06:07Z"
+++

The flip, and only the flip. With neither --db nor TT_SERVER, tt uses the file backend implemented in trailchart-0008; --source db keeps the old behaviour explicit, and TT_SOURCE overrides both. Precedence must be defined rather than accidental (today: files win when --source files). Then decide what the retired verbs mean: export and import disappear in file mode (a repository already is the board), pull and push become no-ops or move only the derived facts, and check stays. settle, renew and events keep refusing in one sentence, and a stale claim needs an explicit act — tt take --reclaim or a documented force-release — because nothing expires without a clock. Proof: the same state x verb table run against the default source, a migration test that this repository's own board (trailchart/trailchart/) reads identically after the flip, and an e2e whose every existing block passes with no TT_DB set. Do not touch util::default_db_path in this card.
