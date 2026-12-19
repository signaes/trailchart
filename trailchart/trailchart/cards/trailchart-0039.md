+++
id = "trailchart-0039"
title = "tt init installs the hook in a git work tree, --no-hooks opts out"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

`tt init` installs the hook by default when it runs inside a git work tree: the invariant only works if a fresh board starts with it, and agents do not remember setup steps.

- `tt init --no-hooks` skips installation.
- Outside a git work tree nothing changes: no hook, no extra output line (the existing test asserts the exact second-run line).
- A conflict (trailchart-0038) prints one warning line naming the path and init still exits 0; the board was created either way.
- JSON output gains a `hooks` key: `installed` | `already` | `skipped` | `conflict`.
- Tests: a git repository installs and the file exists with the executable bit; `--no-hooks` writes nothing and sets no config; a non-git directory's output is byte-identical to today.

## Done evidence

check.sh 0, e2e 0. init runs hooks::install in a git work tree unless --no-hooks; a non-git directory prints the identical line as before (asserted exactly); a conflict prints one stderr warning and init exits 0; JSON gains hooks: installed|already|skipped|conflict. Tests: tests/hooks.rs::init_installs_the_hook_only_in_a_git_work_tree.
