+++
id = "trailchart-0043"
title = "AGENTS.md records the trailer and card-section convention"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

Write the convention into AGENTS.md so the next agent follows it without reading a transcript.

- Commit messages carry `Card: <id>` (repeatable) or `Card: none` with `Why-not: <one line>`.
- The card body is the why record: `## Decisions` (numbered decision, evidence, rejected alternative), `## Done evidence`, `## Session` (a pointer only: agent, model, session id - never a transcript copy, which is personal data and belongs to no tree).
- Names `tt hook commit-msg`, `tt hooks install`, `scripts/why.sh`.
- One new section beside "Work starts on the board"; no existing rule reworded. Depends on 0037 and 0038 having landed, so the text names real verbs.

## Done evidence

AGENTS.md gains one section, "The Card trailer, and what the card body records": Card:/Why-not: trailers, tt hooks install, tt init, tt hook commit-msg, scripts/why.sh, and the body sections Decisions, Done evidence, Review, Session-pointer-only. No existing rule reworded. check.sh 0 with the section in the tree.
