//! Wire shapes for the domain enums and events.
//!
//! The domain carries no serde derives; the encodings live here and convert
//! explicitly so the card file and the HTTP JSON stay a property of this layer.

use serde::{Deserialize, Serialize};

use crate::state::CardId;
use crate::state::{CardEvent, CardState, EventKind, Timestamp};

/// `CardState` as it appears on the wire and in a card file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStateWire {
    /// Exists, nobody is working on it, and it is claimable.
    Idle,
    /// Claimed by a live agent under a lease.
    InProgress,
    /// Not claimable; something outside the current work must move first.
    Blocked,
    /// Work finished; `verified_at` says whether a human accepted it.
    Done,
}

impl From<CardState> for CardStateWire {
    fn from(state: CardState) -> Self {
        match state {
            CardState::Idle => Self::Idle,
            CardState::InProgress => Self::InProgress,
            CardState::Blocked => Self::Blocked,
            CardState::Done => Self::Done,
        }
    }
}

impl From<CardStateWire> for CardState {
    fn from(state: CardStateWire) -> Self {
        match state {
            CardStateWire::Idle => Self::Idle,
            CardStateWire::InProgress => Self::InProgress,
            CardStateWire::Blocked => Self::Blocked,
            CardStateWire::Done => Self::Done,
        }
    }
}

impl PartialEq<CardState> for CardStateWire {
    fn eq(&self, other: &CardState) -> bool {
        CardState::from(*self) == *other
    }
}

/// `EventKind` as it appears on the wire and in the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKindWire {
    /// The card came into being.
    Created,
    /// An agent took the card.
    Claimed,
    /// The owner pushed its lease out.
    Renewed,
    /// The owner handed the card back.
    Released,
    /// Work stopped on purpose.
    Blocked,
    /// The blocker cleared.
    Unblocked,
    /// The work finished.
    Completed,
    /// Another agent reviewed the finished work.
    Reviewed,
    /// Finished work was rejected.
    Reopened,
    /// A human did the work and accepted it in the same act.
    HumanCompleted,
    /// A human accepted finished work.
    Verified,
    /// The owner's lease lapsed.
    LeaseExpired,
    /// A human overrode a live claim.
    ForceReleased,
}

impl From<EventKind> for EventKindWire {
    fn from(kind: EventKind) -> Self {
        match kind {
            EventKind::Created => Self::Created,
            EventKind::Claimed => Self::Claimed,
            EventKind::Renewed => Self::Renewed,
            EventKind::Released => Self::Released,
            EventKind::Blocked => Self::Blocked,
            EventKind::Unblocked => Self::Unblocked,
            EventKind::Completed => Self::Completed,
            EventKind::Reviewed => Self::Reviewed,
            EventKind::Reopened => Self::Reopened,
            EventKind::HumanCompleted => Self::HumanCompleted,
            EventKind::Verified => Self::Verified,
            EventKind::LeaseExpired => Self::LeaseExpired,
            EventKind::ForceReleased => Self::ForceReleased,
        }
    }
}

impl From<EventKindWire> for EventKind {
    fn from(kind: EventKindWire) -> Self {
        match kind {
            EventKindWire::Created => Self::Created,
            EventKindWire::Claimed => Self::Claimed,
            EventKindWire::Renewed => Self::Renewed,
            EventKindWire::Released => Self::Released,
            EventKindWire::Blocked => Self::Blocked,
            EventKindWire::Unblocked => Self::Unblocked,
            EventKindWire::Completed => Self::Completed,
            EventKindWire::Reviewed => Self::Reviewed,
            EventKindWire::Reopened => Self::Reopened,
            EventKindWire::HumanCompleted => Self::HumanCompleted,
            EventKindWire::Verified => Self::Verified,
            EventKindWire::LeaseExpired => Self::LeaseExpired,
            EventKindWire::ForceReleased => Self::ForceReleased,
        }
    }
}

impl PartialEq<EventKind> for EventKindWire {
    fn eq(&self, other: &EventKind) -> bool {
        EventKind::from(*self) == *other
    }
}

impl std::fmt::Display for EventKindWire {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(EventKind::from(*self).as_str())
    }
}

/// One audit entry as it crosses the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventWire {
    /// The record's own identifier; `None` for a synthesized event.
    pub seq: Option<u64>,
    /// Which card moved.
    pub card: String,
    /// What happened.
    pub kind: EventKindWire,
    /// `human`, `system` or `agent:<id>`.
    pub actor: String,
    /// When it happened.
    pub at: Timestamp,
    /// State before.
    pub from: CardStateWire,
    /// State after.
    pub to: CardStateWire,
    /// Why, when the command carried one.
    pub reason: Option<String>,
    /// Card version after the transition.
    pub version: u64,
}

impl From<&CardEvent> for EventWire {
    fn from(event: &CardEvent) -> Self {
        Self {
            seq: event.seq,
            card: event.card.to_string(),
            kind: event.kind.into(),
            actor: event.actor.clone(),
            at: event.at,
            from: event.from.into(),
            to: event.to.into(),
            reason: event.reason.clone(),
            version: event.version,
        }
    }
}

impl From<CardEvent> for EventWire {
    fn from(event: CardEvent) -> Self {
        Self::from(&event)
    }
}

impl TryFrom<EventWire> for CardEvent {
    type Error = crate::state::IdError;

    fn try_from(event: EventWire) -> Result<Self, Self::Error> {
        Ok(Self {
            seq: event.seq,
            card: CardId::parse(event.card)?,
            kind: event.kind.into(),
            actor: event.actor,
            at: event.at,
            from: event.from.into(),
            to: event.to.into(),
            reason: event.reason,
            version: event.version,
        })
    }
}

/// Serde adapter for the `state` field of [`crate::protocol::CardMeta`].
///
/// The card file keeps `CardState` in its Rust type; only this small bridge
/// knows that the file spells it `snake_case`.
pub(crate) mod card_state {
    use super::CardStateWire;
    use crate::state::CardState;
    use serde::Deserialize;
    use serde::Serialize;

    /// Serialize a domain state through its wire form.
    pub fn serialize<S>(state: &CardState, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        CardStateWire::from(*state).serialize(serializer)
    }

    /// Deserialize a domain state through its wire form.
    pub fn deserialize<'de, D>(deserializer: D) -> Result<CardState, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        CardStateWire::deserialize(deserializer).map(CardState::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Actor, AgentId, CardEvent, EventKind};

    fn event(kind: EventKind, from: CardState, to: CardState) -> CardEvent {
        CardEvent {
            seq: Some(7),
            card: CardId::parse("demo-0001").unwrap(),
            kind,
            actor: Actor::Agent(AgentId::parse("hermes").unwrap()).label(),
            at: 1_700_000_000,
            from,
            to,
            reason: Some("why".to_owned()),
            version: 3,
        }
    }

    #[test]
    fn every_state_survives_the_wire_bridge() {
        for state in CardState::ALL {
            let wire = CardStateWire::from(state);
            assert_eq!(wire, state);
            assert_eq!(CardState::from(wire), state);
            let json = serde_json::to_string(&wire).unwrap();
            let parsed: CardStateWire = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, wire);
        }
    }

    #[test]
    fn every_kind_survives_the_wire_bridge() {
        for kind in EventKind::ALL {
            let wire = EventKindWire::from(kind);
            assert_eq!(wire, kind);
            assert_eq!(EventKind::from(wire), kind);
            assert_eq!(wire.to_string(), kind.as_str());
            let json = serde_json::to_string(&wire).unwrap();
            let parsed: EventKindWire = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, wire);
        }
    }

    #[test]
    fn an_event_round_trips_through_its_wire_shape() {
        let cases = [
            (EventKind::Claimed, CardState::Idle, CardState::InProgress),
            (EventKind::Completed, CardState::InProgress, CardState::Done),
        ];
        for (kind, from, to) in cases {
            let original = event(kind, from, to);
            let wire = EventWire::from(&original);
            let json = serde_json::to_string(&wire).unwrap();
            let parsed: EventWire = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, wire);
            let back = CardEvent::try_from(parsed).unwrap();
            assert_eq!(back, original);
        }
    }

    #[test]
    fn a_bad_card_id_in_a_wire_event_is_refused() {
        let mut wire = EventWire::from(&event(
            EventKind::Claimed,
            CardState::Idle,
            CardState::InProgress,
        ));
        wire.card = "not a card id".to_owned();
        assert!(CardEvent::try_from(wire).is_err());
    }

    #[test]
    fn event_wire_field_names_are_pinned() {
        let wire = EventWire::from(&event(
            EventKind::Claimed,
            CardState::Idle,
            CardState::InProgress,
        ));
        let json = serde_json::to_string(&wire).unwrap();
        assert_eq!(
            json,
            r#"{"seq":7,"card":"demo-0001","kind":"claimed","actor":"agent:hermes","at":1700000000,"from":"idle","to":"in_progress","reason":"why","version":3}"#
        );
    }
}
