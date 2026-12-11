//! Responses: the read models the CLI and the board hand out.

use serde::{Deserialize, Serialize};
use trailchart_state::{Card, CardEvent};

/// A card as stored, flattened for output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardView {
    /// Card identity.
    pub id: String,
    /// The project this card belongs to.
    pub project: String,
    /// Short summary, chosen when the card was created.
    pub title: String,
    /// Optional longer description.
    pub body: Option<String>,
    /// One of `idle`, `in_progress`, `blocked`, `done`.
    pub state: String,
    /// Agent holding the card, or the agent that finished it.
    pub owner: Option<String>,
    /// Lease expiry, unix seconds.
    pub lease_expires_at: Option<i64>,
    /// `human`, `dependency` or `self_pause`.
    pub blocked_on: Option<String>,
    /// Why it is blocked.
    pub blocked_reason: Option<String>,
    /// The card that must finish first.
    pub depends_on: Option<String>,
    /// Claims so far.
    pub attempts: u32,
    /// Rejections so far.
    pub reopens: u32,
    /// Optimistic concurrency token.
    pub version: u64,
    /// When a human accepted the finished work.
    pub verified_at: Option<i64>,
    /// Creation time.
    pub created_at: i64,
    /// Last transition.
    pub updated_at: i64,
}

impl CardView {
    /// Build a view from the domain card, its project and its description.
    pub fn new(card: &Card, project: String, title: String, body: Option<String>) -> Self {
        Self {
            id: card.id.to_string(),
            project,
            title,
            body,
            state: card.state.as_str().to_owned(),
            owner: card.owner.as_ref().map(ToString::to_string),
            lease_expires_at: card.lease_expires_at,
            blocked_on: card.blocked_on.map(|b| b.as_str().to_owned()),
            blocked_reason: card.blocked_reason.clone(),
            depends_on: card.depends_on.as_ref().map(ToString::to_string),
            attempts: card.attempts,
            reopens: card.reopens,
            version: card.version,
            verified_at: card.verified_at,
            created_at: card.created_at,
            updated_at: card.updated_at,
        }
    }

    /// A claim whose owner stopped renewing it. Not yet reclaimed: `settle`
    /// does that, and only the claiming path runs it.
    pub fn is_off_trail(&self, now: i64) -> bool {
        self.state == "in_progress" && self.lease_expires_at.is_some_and(|at| at <= now)
    }

    /// Blocked on a human decision.
    pub fn waits_for_human(&self) -> bool {
        self.state == "blocked" && self.blocked_on.as_deref() == Some("human")
    }

    /// Finished but not accepted.
    pub fn awaits_verification(&self) -> bool {
        self.state == "done" && self.verified_at.is_none()
    }
}

/// A project: cards belong to exactly one, and a repository may host several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Stable name, used in card ids and in the directory under `trailchart/`.
    pub slug: String,
    /// Human-facing name.
    pub title: String,
    /// Cards that belong to it.
    pub cards: u32,
}

/// The board, as the human wants to read it: what needs attention first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    /// Blocked on a human decision.
    pub needs_you: Vec<CardView>,
    /// Finished but not accepted.
    pub review: Vec<CardView>,
    /// Claimed, but the owner stopped renewing its lease.
    pub off_trail: Vec<CardView>,
    /// Actively being worked.
    pub in_progress: Vec<CardView>,
    /// Claimable right now.
    pub idle: Vec<CardView>,
    /// Accepted.
    pub done: Vec<CardView>,
}

impl Board {
    /// Sort cards into buckets. Pure: no clock, no writes.
    pub fn sort(views: Vec<CardView>, now: i64) -> Self {
        let mut board = Self::default();
        for view in views {
            match view.state.as_str() {
                "blocked" => board.needs_you.push(view),
                "done" if view.awaits_verification() => board.review.push(view),
                "done" => board.done.push(view),
                "in_progress" if view.is_off_trail(now) => board.off_trail.push(view),
                "in_progress" => board.in_progress.push(view),
                _ => board.idle.push(view),
            }
        }
        board
    }

    /// Cards in the order a human should look at them.
    pub fn ranked(&self) -> impl Iterator<Item = &CardView> {
        self.needs_you
            .iter()
            .chain(self.review.iter())
            .chain(self.off_trail.iter())
            .chain(self.in_progress.iter())
            .chain(self.idle.iter())
            .chain(self.done.iter())
    }
}

/// The result of one command: the card, its audit entry, and whether the call
/// was a replay of an idempotency key that had already been applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// The card, as stored.
    pub card: CardView,
    /// The audit entry.
    pub event: CardEvent,
    /// True when this event id had already been applied and nothing changed.
    pub replayed: bool,
}
