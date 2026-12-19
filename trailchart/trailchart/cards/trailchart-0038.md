+++
id = "trailchart-0038"
title = "tt hooks install|status|uninstall and the tracked .githooks/commit-msg shim"
state = "idle"
created = "2026-12-19T10:11:22Z"
+++

`tt hooks install|status|uninstall` manages the repository hook that runs `tt hook commit-msg`.

- `install` writes `.githooks/commit-msg` (mode 755, tracked in git, no absolute paths: it execs `tt` from PATH, else `$HOME/.local/bin/tt`, else prints a warning and exits 0, so a GUI editor with a thin PATH never blocks commits), then sets `git config core.hooksPath .githooks`. A second run prints `already installed`.
- Refuses with exit 4 and names the path when `core.hooksPath` already points elsewhere (husky, lefthook, pre-commit framework) or `.git/hooks/commit-msg` exists and is not ours.
- `status` prints one line: `installed (.githooks/commit-msg)`, `not installed`, `conflict: <where>`, or `not a git repository`; exit 0 in every case.
- `uninstall` unsets `core.hooksPath` and removes `.githooks/commit-msg` only when they are ours; otherwise refuses naming what it found.
- Shells out to git the way files/history.rs does. Tests drive real git in temp directories. manual.md documents the verbs.
