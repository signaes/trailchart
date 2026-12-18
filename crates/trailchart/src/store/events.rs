//! The event log: reading trimmed history and writing one accepted transition.

use rusqlite::{Connection, OptionalExtension, Row};

use crate::state::{CardEvent, EventKind};
use crate::store::cards::{parse_card_id, parse_state};
use crate::store::db::Store;
use crate::store::error::StoreError;

impl Store {
    /// Recent events, newest first, optionally narrowed to one card, one actor or
    /// an instant. A `limit` of zero means every row: `tt log` promises the whole
    /// history, and a silent cap would make that promise false.
    pub fn events(
        &self,
        card: Option<&str>,
        actor: Option<&str>,
        since: Option<i64>,
        limit: u32,
    ) -> Result<Vec<CardEvent>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT * FROM card_events
             WHERE (?1 IS NULL OR card = ?1)
               AND (?2 IS NULL OR actor = ?2)
               AND (?3 IS NULL OR at >= ?3)
             ORDER BY at DESC, seq DESC LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![
                card,
                actor,
                since,
                if limit == 0 { -1 } else { i64::from(limit) }
            ],
            raw_event_from_row,
        )?;
        let mut events = Vec::new();
        for row in rows {
            events.push(row?.to_event()?);
        }
        Ok(events)
    }
}

struct RawEvent {
    seq: i64,
    card: String,
    kind: String,
    actor: String,
    at: i64,
    from: String,
    to: String,
    reason: Option<String>,
    version: i64,
}

impl RawEvent {
    fn to_event(&self) -> Result<CardEvent, StoreError> {
        Ok(CardEvent {
            seq: Some(
                u64::try_from(self.seq)
                    .map_err(|_| StoreError::Corrupt("event seq out of range".to_owned()))?,
            ),
            card: parse_card_id(&self.card)?,
            kind: EventKind::parse(&self.kind)
                .ok_or_else(|| StoreError::Corrupt(format!("unknown event '{}'", self.kind)))?,
            actor: self.actor.clone(),
            at: self.at,
            from: parse_state(&self.from)?,
            to: parse_state(&self.to)?,
            reason: self.reason.clone(),
            version: u64::try_from(self.version)
                .map_err(|_| StoreError::Corrupt("event version out of range".to_owned()))?,
        })
    }
}

fn raw_event_from_row(row: &Row<'_>) -> rusqlite::Result<RawEvent> {
    Ok(RawEvent {
        seq: row.get("seq")?,
        card: row.get("card")?,
        kind: row.get("kind")?,
        actor: row.get("actor")?,
        at: row.get("at")?,
        from: row.get("from_state")?,
        to: row.get("to_state")?,
        reason: row.get("reason")?,
        version: row.get("version")?,
    })
}

pub(super) fn event_by_id(
    conn: &Connection,
    event_id: &str,
) -> Result<Option<CardEvent>, StoreError> {
    let raw = conn
        .query_row(
            "SELECT * FROM card_events WHERE event_id=?1",
            [event_id],
            raw_event_from_row,
        )
        .optional()?;
    match raw {
        Some(raw) => Ok(Some(raw.to_event()?)),
        None => Ok(None),
    }
}

pub(super) fn insert_event(
    conn: &Connection,
    event_id: &str,
    event: &CardEvent,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO card_events (event_id, card, kind, actor, at, from_state, to_state, reason, version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![
            event_id,
            event.card.as_str(),
            event.kind.as_str(),
            event.actor,
            event.at,
            event.from.as_str(),
            event.to.as_str(),
            event.reason,
            event.version as i64
        ],
    )?;
    Ok(())
}
