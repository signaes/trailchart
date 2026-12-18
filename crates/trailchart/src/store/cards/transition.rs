//! The transitions the store performs on a card: one command and one settle.

use crate::protocol::Outcome;
use crate::state::{Actor, Command, apply as apply_command, settle as settle_card};
use crate::store::cards::{CARD_SELECT, RawCard, current_version, load_raw, raw_from_row};
use crate::store::db::Store;
use crate::store::error::{StoreError, classify};
use crate::store::events::{event_by_id, insert_event};

impl Store {
    /// Apply one command inside a transaction.
    ///
    /// `event_id` makes retries safe: replaying the same id returns the stored
    /// result instead of applying the command twice.
    pub fn apply(
        &mut self,
        id: &str,
        actor: &Actor,
        command: &Command,
        event_id: &str,
        now: i64,
    ) -> Result<Outcome, StoreError> {
        if event_id.trim().is_empty() {
            return Err(StoreError::Invalid("event id cannot be empty".to_owned()));
        }
        let tx = self.conn.transaction()?;

        if let Some(event) = event_by_id(&tx, event_id)? {
            let raw = load_raw(&tx, id)?.ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
            return Ok(Outcome {
                card: raw.to_view()?,
                event: event.into(),
                replayed: true,
            });
        }

        let raw = load_raw(&tx, id)?.ok_or_else(|| StoreError::NotFound(id.to_owned()))?;
        let card = raw.to_card()?;
        let transition = apply_command(&card, actor, command, now).map_err(classify)?;
        let next = &transition.card;

        let updated = tx.execute(
            "UPDATE cards SET state=?1, owner=?2, lease_expires_at=?3, blocked_on=?4,
                 blocked_reason=?5, depends_on=?6, attempts=?7, reopens=?8, version=?9,
                 verified_at=?10, reviewed_by=?11, reviewed_at=?12, reviewed_version=?13,
                 evidence=?14, updated_at=?15
             WHERE id=?16 AND version=?17",
            rusqlite::params![
                next.state.as_str(),
                next.owner.as_ref().map(ToString::to_string),
                next.lease_expires_at,
                next.blocked_on.map(|b| b.as_str()),
                next.blocked_reason,
                next.depends_on.as_ref().map(ToString::to_string),
                next.attempts as i64,
                next.reopens as i64,
                next.version as i64,
                next.verified_at,
                next.reviewed_by.as_ref().map(ToString::to_string),
                next.reviewed_at,
                next.reviewed_version.map(|v| v as i64),
                next.evidence,
                next.updated_at,
                next.id.as_str(),
                card.version as i64,
            ],
        )?;
        if updated != 1 {
            let actual = current_version(&tx, id)?.unwrap_or(card.version);
            return Err(StoreError::Conflict {
                expected: card.version,
                actual,
            });
        }

        insert_event(&tx, event_id, &transition.event)?;
        tx.commit()?;

        Ok(Outcome {
            card: raw.into_view(next),
            event: transition.event.into(),
            replayed: false,
        })
    }

    /// Reclaim every claim whose lease has lapsed.
    ///
    /// Called by the claiming path, never by the board view: seeing an
    /// off-trail card is information, not a reason to take it away.
    pub fn settle(
        &mut self,
        project: Option<&str>,
        now: i64,
    ) -> Result<Vec<crate::state::CardEvent>, StoreError> {
        let tx = self.conn.transaction()?;
        let raws = {
            let sql = format!(
                "{CARD_SELECT}
                 WHERE c.state='in_progress' AND c.lease_expires_at IS NOT NULL
                   AND c.lease_expires_at <= ?1 AND (?2 IS NULL OR p.slug = ?2)"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map(rusqlite::params![now, project], raw_from_row)?;
            let mut collected: Vec<RawCard> = Vec::new();
            for row in rows {
                collected.push(row?);
            }
            collected
        };

        let mut events = Vec::new();
        for raw in raws {
            let card = raw.to_card()?;
            let Some(transition) = settle_card(&card, now).map_err(classify)? else {
                continue;
            };
            let next = &transition.card;
            let updated = tx.execute(
                "UPDATE cards SET state=?1, owner=NULL, lease_expires_at=NULL, version=?2, updated_at=?3
                 WHERE id=?4 AND version=?5",
                rusqlite::params![
                    next.state.as_str(),
                    next.version as i64,
                    next.updated_at,
                    next.id.as_str(),
                    card.version as i64
                ],
            )?;
            if updated == 1 {
                let event_id = format!("lease:{}:{}", card.id, next.version);
                insert_event(&tx, &event_id, &transition.event)?;
                events.push(transition.event);
            }
        }
        tx.commit()?;
        Ok(events)
    }
}
