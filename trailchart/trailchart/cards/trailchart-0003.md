+++
id = "trailchart-0003"
title = "Bind a token to a project, not just to an agent"
state = "idle"
created = "2026-12-10T22:03:25Z"
+++

A token names an agent and a scope, not a project: one agent token can act on every project on the board. The column exists nowhere and the check does not either. Needs a tokens.project column (migration), a server-side refusal when the card belongs to another project, and a decision on whether a human token spans all projects.

## Decision

**A human token spans every project.** An agent token is bound to one project and refused (403, never 401) on a card that belongs to another.

- `tokens.project` (migration 004) holds the slug. NULL means *unbound*: every token minted before the column existed keeps working and keeps spanning the board.
- `tt token add <agent> --project <slug>` binds one. A human token may not be bound — it already spans everything, and recording a narrower scope it does not honour would be a lie.
- Enforcement lives on the server: every write, plus `GET /cards/{id}`, is refused with a message naming both projects. Reads that can be narrowed (`/cards`, `/board`, `/settle`) are narrowed to the token's project, and asking for another project is the same 403. Creating without `--project` lands in the bound project, never in `default`.
