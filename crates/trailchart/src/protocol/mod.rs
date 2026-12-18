//! The wire: the shapes the CLI and the server exchange.
//!
//! Nothing here knows about SQLite, axum or clap. It sits on [`crate::state`]
//! for the domain and on `serde` for the encoding. That is enough for the CLI
//! and the server to share one definition, which is the reason both sides
//! cannot drift.

mod board_file;
mod card_doc;
mod command;
mod error;
mod review;
mod stamp;
mod view;
mod wire;

pub use board_file::{BoardFile, FORMAT_VERSION};
pub use card_doc::{CardDoc, CardMeta, DocError};
pub use command::{CommandRequest, CreateCard, RequestError, ValidatedCommand};
pub use error::ErrorBody;
pub use review::{ReviewRequest, ValidatedReview};
pub use stamp::{format as format_stamp, parse as parse_stamp};
pub use view::{Board, CardView, Outcome, Project};
pub use wire::{CardStateWire, EventKindWire, EventWire};
