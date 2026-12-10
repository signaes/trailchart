//! Declarative reconciliation: what a card file asks for, versus what the board
//! says, turned into at most one legal command.
//!
//! A card in a repository states the state it wants (`state = "done"`). Pushing
//! is not a replay of history but a comparison of intent with reality: the same
//! file pushed twice sends nothing the second time, and a file that asks for
//! something the board cannot do from here is reported rather than forced through
//! two transitions that nobody asked for.

use crate::card::{BlockedOn, Card, CardState};
use crate::id::AgentId;
use crate::machine::{Actor, Command};

/// What a card file wants.
#[derive(Debug, Clone)]
pub struct Intent<'a> {
    /// The state the file declares.
    pub state: CardState,
    /// Blocker, when the file says `blocked`.
    pub blocked_on: Option<BlockedOn>,
    /// Why it is blocked; mandatory when blocked.
    pub blocked_reason: Option<&'a str>,
    /// Lease to ask for when claiming.
    pub lease: i64,
    /// Reason recorded on transitions that carry one.
    pub why: &'a str,
}

/// The three facts reconciliation needs from the board, so the CLI can feed it a
/// wire view and the server a stored card without either building the other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Current state.
    pub state: CardState,
    /// Who holds it, if anyone.
    pub owner: Option<AgentId>,
    /// Optimistic concurrency token.
    pub version: u64,
}

impl Snapshot {
    /// Read the snapshot out of a stored card.
    pub fn of(card: &Card) -> Self {
        Self {
            state: card.state,
            owner: card.owner.clone(),
            version: card.version,
        }
    }
}

/// What pushing one card would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// The board already agrees; nothing to send.
    Settled,
    /// One legal command moves the board towards the file.
    Send(Command),
    /// The file asks for something the board cannot do from here.
    Stuck(String),
}

/// Decide what one card needs. Pure: no clock, no I/O, no guessing.
pub fn reconcile(intent: &Intent<'_>, board: &Snapshot, actor: &Actor) -> Decision {
    use CardState::{Blocked, Done, Idle, InProgress};
    use Decision::{Send, Settled, Stuck};

    let version = board.version;
    let mine = actor.agent().is_some() && board.owner.as_ref() == actor.agent();
    let holder = board
        .owner
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_else(|| "nobody".to_owned());

    match (intent.state, board.state) {
        (a, b) if a == b => Settled,

        // The file releases; the board holds.
        (Idle, InProgress) if mine => Send(Command::release(Some(intent.why), version)),
        (Idle, InProgress) if actor.is_human() => Send(Command::force_release(intent.why, version)),
        (Idle, InProgress) => Stuck(format!(
            "held by {holder}; only its owner or a human can hand it back"
        )),
        (Idle, Blocked) => Send(Command::unblock(version)),
        (Idle, Done) => Send(Command::reopen(intent.why, version)),

        // The file picks work up. Ownership is the board's to give, so a card
        // held by someone else is settled: the repository's wish is satisfied.
        (InProgress, Idle) => Send(Command::claim(intent.lease, version)),
        (InProgress, Blocked) => Stuck("blocked; unblock it, then push again".to_owned()),
        (InProgress, Done) => {
            Stuck("already done; reopen it first if the work is not finished".to_owned())
        }

        // The file parks work.
        (Blocked, Idle) => park(intent, version),
        (Blocked, InProgress) if mine => park(intent, version),
        (Blocked, InProgress) => Stuck(format!(
            "held by {holder}; only its owner can say why it is blocked"
        )),
        (Blocked, Done) => Stuck("already done; reopen it first".to_owned()),

        // The file finishes work.
        (Done, InProgress) if mine => Send(Command::done(Some(intent.why), version)),
        (Done, InProgress) if actor.is_human() => Send(Command::human_done(intent.why, version)),
        (Done, InProgress) => Stuck(format!(
            "held by {holder}; only its owner or a human can finish it"
        )),
        (Done, Idle) if actor.is_human() => Send(Command::human_done(intent.why, version)),
        (Done, Idle) => Stuck("not started: claim it first, or push as a human".to_owned()),
        (Done, Blocked) => Stuck("blocked; unblock it, then push again".to_owned()),

        // Everything else is a pair the state machine does not allow.
        (intent_state, board_state) => Stuck(format!(
            "cannot go from {} to {} with one command",
            board_state.as_str(),
            intent_state.as_str()
        )),
    }
}

/// A file that says `blocked` must also say why; guessing is not reconciliation.
fn park(intent: &Intent<'_>, version: u64) -> Decision {
    use Decision::{Send, Stuck};
    match (intent.blocked_on, intent.blocked_reason) {
        (Some(on), Some(reason)) if !reason.trim().is_empty() => {
            Send(Command::block(on, reason, None, version))
        }
        _ => Stuck("state is blocked but the file has no blocked_on/blocked_reason".to_owned()),
    }
}
