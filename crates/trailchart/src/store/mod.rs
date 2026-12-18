//! Persistence and read models for trailchart.
//!
//! Only [`Store`] touches SQLite. Everything that wants to change a card goes
//! through the state machine in [`crate::state`], so the database can never
//! hold a shape the machine would not produce on its own.

mod cards;
mod db;
mod error;
mod events;
mod migrations;
mod reviews;
mod tokens;

pub use db::{DEFAULT_PROJECT, Store};
pub use error::StoreError;
pub use tokens::{Scope, TokenIdentity, TokenRow, generate_token, handle, hash_token};

// The read models are wire types: they are defined in `crate::protocol` and
// re-exported here so existing call sites keep working.
pub use crate::protocol::{Board, CardView, Outcome, Project};
