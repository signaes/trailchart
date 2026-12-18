//! One crate, one module per layer.
//!
//! ```text
//!   state  <-  protocol  <-  store  <-  { cli, server }
//! ```
//!
//! `state` is the domain; `protocol` is the wire and may only see `state`;
//! `store` persists and may see both; `cli` and `server` are siblings that must
//! never import each other. The layering is a module rule now, enforced by
//! `scripts/check-boundary.sh` over the source, not by Cargo.
//!
//! The library surface is internal: the two binaries are the product, and a
//! layer becomes a crate of its own only when something outside this repository
//! needs it.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]

pub mod cli;
pub mod protocol;
#[cfg(feature = "server")]
pub mod server;
pub mod state;
pub mod store;
