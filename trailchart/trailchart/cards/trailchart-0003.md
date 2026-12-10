+++
id = "trailchart-0003"
title = "Bind a token to a project, not just to an agent"
state = "idle"
created = "2026-12-10T22:03:25Z"
+++

A token names an agent and a scope, not a project: one agent token can act on every project on the board. The column exists nowhere and the check does not either. Needs a tokens.project column (migration), a server-side refusal when the card belongs to another project, and a decision on whether a human token spans all projects.
