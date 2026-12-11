+++
id = "trailchart-0017"
title = "Let an unbound agent token create a project"
state = "in_progress"
owner = "hermes"
claimed_at = "2026-12-11T13:41:12Z"
attempts = 1
created = "2026-12-11T13:38:43Z"
+++

Creating a project is board structure, not a verdict, and an agent that cannot create one has to ask a human to run a command it is otherwise trusted to run. Relax it for agent tokens that are unbound: a token bound to one project creates nothing outside it, which is the rule access.rs already enforces for reads and card writes.

The human-only verbs stay as they are: verify, force-release, token minting. Change create_project in server/handlers.rs to check the binding instead of the scope, keep the same Forbidden shape and message naming the bound project, and cover both branches in tests/api.rs.
