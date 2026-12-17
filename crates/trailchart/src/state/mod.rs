//! Pure domain model for trailchart cards.
//!
//! This module holds no I/O, no clock and no database handle. Every function
//! takes `now` as an argument, which is what makes the whole state machine
//! deterministic and testable in a table.
//!
//! Four states, and everything else is a field:
//!
//! ```text
//!            claim                block
//!   idle ───────────► in_progress ──────► blocked
//!     ▲                    │  │             │
//!     │ release / expiry   │  │ done        │ unblock
//!     └────────────────────┘  └──────┐      │
//!     ▲                              ▼      ▼
//!     │ reopen                     done ◄───┘
//!     └──────────────────────────────┘
//! ```
//!
//! - `restarted` / `revisited` is not a state: it is `reopen` plus a counter.
//! - `paused` is not a state: it is `blocked` with [`BlockedOn::SelfPause`].
//! - `created` is not a state: it is the row's `created_at`.

mod card;
mod id;
mod machine;
mod reconcile;
pub mod review;

pub use card::{BlockedOn, Card, CardState, Invariant, LeaseSecs, Timestamp};
pub use id::{AgentId, CardId, IdError};
pub use machine::{
    Actor, CardEvent, Command, EventKind, Transition, TransitionError, apply, settle,
};
pub use reconcile::{Decision, Intent, Snapshot, reconcile};
pub use review::{
    ReviewDecision, approve, approve as approve_review, decide, decide as decide_review, reject,
    reject as reject_review,
};
