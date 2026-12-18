//! The review aggregate: recording a review and rejecting reviewed work.

use crate::protocol::Outcome;
use crate::state::{AgentId, approve_review, reject_review};
use crate::store::cards::{current_version, load_raw};
use crate::store::db::Store;
use crate::store::error::{StoreError, classify};
use crate::store::events::{event_by_id, insert_event};

impl Store {
    /// Record a review annotation on a `done` card.
    ///
    /// The annotation binds to the current version and leaves it alone; only
    /// the review columns and the event log move. The event shares the card's
    /// version with the transition it annotates, which migration 006 allows.
    pub fn review(
        &mut self,
        id: &str,
        reviewer: &AgentId,
        expected_version: u64,
        evidence: &str,
        event_id: &str,
        now: i64,
    ) -> Result<Outcome, StoreError> {
        if event_id.trim().is_empty() {
            return Err(StoreError::Invalid("event id cannot be empty".to_owned()));
        }
        if evidence.trim().is_empty() {
            return Err(StoreError::Invalid(
                "review requires a non-empty --evidence (what was run, what was read, what was not checked)"
                    .to_owned(),
            ));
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
        let (next, event) =
            approve_review(&card, reviewer, expected_version, evidence, now).map_err(classify)?;
        let updated = tx.execute(
            "UPDATE cards SET reviewed_by=?1, reviewed_at=?2, reviewed_version=?3, evidence=?4
             WHERE id=?5 AND version=?6",
            rusqlite::params![
                next.reviewed_by.as_ref().map(ToString::to_string),
                next.reviewed_at,
                next.reviewed_version.map(|v| v as i64),
                next.evidence,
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
        insert_event(&tx, event_id, &event)?;
        tx.commit()?;
        Ok(Outcome {
            card: raw.into_view(&next),
            event: event.into(),
            replayed: false,
        })
    }

    /// Reject reviewed work: a transition back to `in_progress` with the
    /// reviewer's reason recorded on the `reopened` event.
    pub fn reject_review(
        &mut self,
        id: &str,
        reviewer: &AgentId,
        expected_version: u64,
        reason: &str,
        event_id: &str,
        now: i64,
    ) -> Result<Outcome, StoreError> {
        if event_id.trim().is_empty() {
            return Err(StoreError::Invalid("event id cannot be empty".to_owned()));
        }
        if reason.trim().is_empty() {
            return Err(StoreError::Invalid(
                "review --reject requires a non-empty --reason".to_owned(),
            ));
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
        let transition =
            reject_review(&card, reviewer, expected_version, reason, now).map_err(classify)?;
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
}
