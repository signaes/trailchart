+++
id = "trailchart-0023"
title = "The default project is called main"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-15T20:28:44Z"
+++

Decided: the unnamed project is main, not default. It is one constant, DEFAULT_PROJECT in store/db.rs, and 29 references that agree with it, which is the easy half. The hard half is that a project slug is not a label: card ids are slug plus number, so a board holding trailchart/default/ holds cards called default-0001, and renaming the project renames every id and therefore every line of the log that refers to one. That is why this is a card and not a search and replace. What follows from it. One, the constant becomes main, and the tests that assert on ids and on messages change with it, which is a mechanical pass but a wide one. Two, a database that has rows with project set to default needs a migration that updates cards and the events that name the card ids, or the log points at cards that no longer exist. Three, a repository that already holds trailchart/default/ must not be silently adopted as main: check reports it, naming the directory, the new name and the exact git mv that renames it, because a hand migration that rewrites ids is a decision a human makes with the diff in front of them, not something a tool does on a hunch. Four, our own boards are unaffected: they use trailchart/ and leakguard/, never default, so this is the last cheap moment to do it. Acceptance: DEFAULT_PROJECT is main; a fresh database puts unassigned cards in main; the migration moves existing default rows and their events; check refuses a trailchart/default/ with the remedy in the message; the suite green with no test expecting default-0001; README, manual, skills and AGENTS consistent; and tt project ls shows main once, not twice.

## Decisions

From 773c142 (test(e2e): the suite asserts the rules we have, not the ones we had):

Three assertions encoded behaviour that changed under them: an unbound agent token may
now create a project (trailchart-0017), the slug that line creates is therefore no longer
an unknown project, and the unnamed project is main (trailchart-0023). The suite is green
again, and the legacy-id scenario now names the card it is about instead of relying on a
directory nothing created.
