//! Persistence and read models for trailchart.
//!
//! Only [`Store`] touches SQLite. Everything that wants to change a card goes
//! through the state machine in `trailchart-state`, so the database can never
//! hold a shape the machine would not produce on its own.

mod error;
mod migrations;
mod store;
mod tokens;

pub use error::StoreError;
pub use store::{DEFAULT_PROJECT, Store};
pub use tokens::{Scope, TokenIdentity, TokenRow, generate_token, handle, hash_token};

// The read models are wire types: they are defined in `trailchart-protocol` and
// re-exported here so existing call sites keep working.
pub use trailchart_protocol::{Board, CardView, Outcome, Project};
