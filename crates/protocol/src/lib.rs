//! The wire: the shapes the CLI and the server exchange.
//!
//! Nothing here knows about SQLite, axum or clap. It depends on
//! `trailchart-state` for the domain and on `serde` for the encoding. That is
//! enough for the CLI and the server to be built, versioned and deployed apart,
//! and it is the reason both sides cannot drift: there is one definition.

mod command;
mod error;
mod view;

pub use command::{CommandRequest, CreateCard, RequestError, ValidatedCommand};
pub use error::ErrorBody;
pub use view::{Board, CardView, Outcome, Project};
