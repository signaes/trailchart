+++
id = "trailchart-0037"
title = "tt hook commit-msg: require a Card trailer naming a real card"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

A commit links itself to the card it serves through a git trailer, so the link is machine-readable (`git log --format=%(trailers:key=Card)`) and survives rebase, and a hook can refuse a commit that has none.

New verb `tt hook commit-msg <message-file>`:

- Parses the trailer block (the last paragraph of the message: `Key: value` lines; key matched case-insensitively; `Card:` may repeat; `Why-not:` single).
- Finds the board by walking up from the working directory; with no `trailchart/` directory it exits 0 silently - the hook must never block a commit in an unrelated repository.
- Every `Card:` value must name a card file that exists at `trailchart/*/cards/<id>.md`. `Card: none` requires a non-empty `Why-not:` and may not appear beside a real card id.
- No `Card:` trailer: exit 4 with a message naming both remedies (`Card: <id>`, or `Card: none` plus `Why-not: <line>`) and how to amend the commit.
- Reports every problem in one pass, one per line (GEN-06).
- Pure parsing lives in cli/trailer.rs with a table test; the verb is a thin shell over it; manual.md documents `tt hook`.

## Done evidence

check.sh 0, e2e 0. cli/trailer.rs parses the last paragraph (case-insensitive keys, repeating Card, continuation lines ignored) and reports every problem in one pass; cli/hook.rs::commit_msg exits 0 outside a board and 4 listing every problem otherwise. Tests: trailer.rs unit table plus tests/hooks.rs (hook_requires_a_card_trailer_naming_a_real_card, hook_is_silent_outside_a_board). manual.md documents tt hook.
