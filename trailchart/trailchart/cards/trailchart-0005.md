+++
id = "trailchart-0005"
title = "Revoke one token, not every token of an agent"
state = "idle"
created = "2026-12-10T22:24:22Z"
+++

tokens has no identifier beyond token_hash, and revoke kills every token an agent owns, so one leaked token forces a mass rotation. Add a per-token handle: tt token ls prints a short id (the first 8 characters of the hash, which reveal nothing usable), and tt token revoke <id> revokes exactly that row, refusing an ambiguous prefix with the number of matches instead of guessing. No schema change is needed: token_hash is already the primary key.
