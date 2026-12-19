+++
id = "trailchart-0032"
title = "serde leaves the domain"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: state/id.rs, state/card.rs and state/machine.rs all derive Serialize and Deserialize, which RUST-06 and GEN-03 forbid: domain types carry behaviour and no format attributes, and the wire types at the edge are where a format belongs. The cost is not purity for its own sake: a serde derive on a domain type makes the file format a property of the domain, so a change to the format forces a change to the state machine, and a change inside the machine silently changes the format. Work: move the derives to protocol, where card_doc and the wire types already live; convert at the boundary, explicitly, so the conversion is a function that can be tested rather than an attribute that cannot. Keep the golden round-trip test, which is the contract the split has to preserve. Acceptance: no serde derive inside state/; the card file still round-trips byte-identically; the JSON the CLI and the server emit unchanged, proven by the existing wire tests passing with no assertion edited; and the conversion functions covered by their own table.

## Decisions

From 70c18da (refactor: the crate opens with its lints, and serde leaves the domain):

From the principles audit, cards 0029 and 0032, in that order and gated after each.
The crate root now forbids unsafe_code, denies missing_docs and denies unwrap_used, and what
is public is documented. The unwraps in library code went away rather than being allowed: the
ones left are in tests, where clippy.toml says so once instead of twenty-six times.
serde no longer appears in state/: the derives moved to protocol/wire.rs and the boundary
converts explicitly, so a change to the file format stops forcing a change to the state
machine, and the golden round-trip test keeps its role as the contract.
Verified: check.sh 0 in both feature sets, e2e 0, zero serde mentions in state/, the three
lints at the crate root.
