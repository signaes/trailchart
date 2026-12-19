+++
id = "trailchart-0003"
title = "Bind a token to a project, not just to an agent"
state = "idle"
created = "2026-12-10T22:03:25Z"
+++

A token names an agent and a scope, not a project: one agent token can act on every project on the board. The column exists nowhere and the check does not either. Needs a tokens.project column (migration), a server-side refusal when the card belongs to another project, and a decision on whether a human token spans all projects.

## Decisions

From a8219aa (docs(agents): a manual shipped in the binary, a skill, and the rule that work starts on a card):

`crates/cli/src/manual.md` is the agent-facing contract as eight sections
(lifecycle, verbs, states, errors, log, files, tokens, rules), written against the
code rather than the prose. The `tt man` subcommand that will print it is NOT built
yet: this commit lands the text, so the wiring has nothing to invent.
`skills/trailchart/SKILL.md` is the loadable form of the same thing — the loop, the
rules that make the board trustworthy, the exit codes to branch on — and points at
`tt man` for the whole contract instead of duplicating it.
AGENTS.md gains "Work starts on the board": new work begins as a card in
trailchart/trailchart/cards/ stating what changes and how we will know it worked,
with the card id cited in the commit that closes it.
Also: card trailchart-0003 records the project-scope decision, and trailchart-0006
collects the seven places where README and AGENTS.md disagree with the code — found
by the agent writing the manual, each one a choice of which side to fix.
