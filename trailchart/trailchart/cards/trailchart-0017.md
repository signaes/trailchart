+++
id = "trailchart-0017"
title = "Let an unbound agent token create a project"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-11T13:38:43Z"
+++

Creating a project is board structure, not a verdict, and an agent that cannot create one has to ask a human to run a command it is otherwise trusted to run. Relax it for agent tokens that are unbound: a token bound to one project creates nothing outside it, which is the rule access.rs already enforces for reads and card writes.

The human-only verbs stay as they are: verify, force-release, token minting. Change create_project in server/handlers.rs to check the binding instead of the scope, keep the same Forbidden shape and message naming the bound project, and cover both branches in tests/api.rs.

## Decisions

From 773c142 (test(e2e): the suite asserts the rules we have, not the ones we had):

Three assertions encoded behaviour that changed under them: an unbound agent token may
now create a project (trailchart-0017), the slug that line creates is therefore no longer
an unknown project, and the unnamed project is main (trailchart-0023). The suite is green
again, and the legacy-id scenario now names the card it is about instead of relying on a
directory nothing created.
