+++
id = "trailchart-0040"
title = "tt doctor reports hook status on a file board"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

`tt doctor` is where a reader checks how the CLI resolved its target; whether the commit hook is in place belongs there, because an uninstalled hook is the first reason a commit carries no `Card:` trailer.

- Text line: `hooks:  installed (.githooks/commit-msg)` | `hooks:  not installed` | `hooks:  conflict: <path>` | `hooks:  not a git repository`.
- JSON gains a `hooks` key with the same states, `null` when the resolved source is not a file board (a database or server has no repository hook).
- Reuses the status function from trailchart-0038. Tests for installed and not installed.

## Done evidence

check.sh 0, e2e 0. doctor prints `hooks:  <state>` on a file board and adds "hooks" to its JSON (null when the source is not a file board). Tests: tests/hooks.rs::doctor_prints_the_hook_state_on_a_file_board.
