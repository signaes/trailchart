//! Persistence and read models for trailchart.
//!
//! Only [`Store`] touches SQLite. Everything that wants to change a card goes
//! through the state machine in `trailchart-state`, so the database can never
//! hold a shape the machine would not produce on its own.

mod error;
mod store;
mod tokens;
mod view;

pub use error::StoreError;
pub use store::{Outcome, Store};
pub use tokens::{Scope, TokenIdentity, TokenRow, generate_token, hash_token};
pub use view::{Board, CardView};
