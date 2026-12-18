+++
id = "trailchart-0033"
title = "No Result with a String for the error, and the edge decides"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: store/tokens.rs returns Result<TokenIdentity, String>, which RUST-03 forbids outright: it breaks the ? at any edge that speaks another error type and it says what went wrong in nobody's words. It is one function, so the temptation is to call it a nit; the rule exists because the next one is copied from it. Second half of the card: RUST-03 asks for anyhow at the binary edge and the crate has none at all - every failure is a typed CliError with an exit code, which may be the better answer for a tool whose exit codes are the contract. Decide, and write the decision where the next agent looks: either the binary edge adopts anyhow for the paths that only decide 1 versus 2, or the principle gets a recorded exception with the reason the exit code contract makes it wrong here. Acceptance: no Result with String in the crate; the tokens function returns a type that names its failure; the decision recorded in AGENTS.md or in the code comment at the edge; and the exit-code table unchanged, since that is the part users depend on.
