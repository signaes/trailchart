+++
id = "trailchart-0038"
title = "tt hooks install|status|uninstall and the tracked .githooks/commit-msg shim"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

`tt hooks install|status|uninstall` manages the repository hook that runs `tt hook commit-msg`.

- `install` writes `.githooks/commit-msg` (mode 755, tracked in git, no absolute paths: it execs `tt` from PATH, else `$HOME/.local/bin/tt`, else prints a warning and exits 0, so a GUI editor with a thin PATH never blocks commits), then sets `git config core.hooksPath .githooks`. A second run prints `already installed`.
- Refuses with exit 4 and names the path when `core.hooksPath` already points elsewhere (husky, lefthook, pre-commit framework) or `.git/hooks/commit-msg` exists and is not ours.
- `status` prints one line: `installed (.githooks/commit-msg)`, `not installed`, `conflict: <where>`, or `not a git repository`; exit 0 in every case.
- `uninstall` unsets `core.hooksPath` and removes `.githooks/commit-msg` only when they are ours; otherwise refuses naming what it found.
- Shells out to git the way files/history.rs does. Tests drive real git in temp directories. manual.md documents the verbs.

## Done evidence

check.sh 0, e2e 0. cli/hooks.rs: install writes .githooks/commit-msg (755; PATH then ~/.local/bin then warn+exit 0) and sets core.hooksPath .githooks; another core.hooksPath or a foreign .git/hooks/commit-msg refuses exit 4 naming it; status and uninstall read the same facts. Tests: tests/hooks.rs (round trip, outside git, conflict). Installed in this repo: hooks status prints installed (.githooks/commit-msg).
