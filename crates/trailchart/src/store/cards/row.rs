//! Database rows mapped into the card and event domain types.

use rusqlite::{Connection, OptionalExtension, Row};

use crate::protocol::CardView;
use crate::state::{AgentId, BlockedOn, Card, CardId, CardState};
use crate::store::error::StoreError;

/// Every card read joins its project, so a view can name it.
pub(in crate::store) const CARD_SELECT: &str = "SELECT c.*, p.slug AS project \
                          FROM cards c JOIN projects p ON p.id = c.project_id";

/// A row, before its strings are validated into domain types.
pub(in crate::store) struct RawCard {
    id: String,
    project: String,
    title: String,
    body: Option<String>,
    state: String,
    owner: Option<String>,
    lease_expires_at: Option<i64>,
    blocked_on: Option<String>,
    blocked_reason: Option<String>,
    depends_on: Option<String>,
    attempts: i64,
    reopens: i64,
    version: i64,
    verified_at: Option<i64>,
    reviewed_by: Option<String>,
    reviewed_at: Option<i64>,
    reviewed_version: Option<i64>,
    evidence: Option<String>,
    created_at: i64,
    updated_at: i64,
}

impl RawCard {
    pub(in crate::store) fn to_card(&self) -> Result<Card, StoreError> {
        Ok(Card {
            id: parse_card_id(&self.id)?,
            state: parse_state(&self.state)?,
            owner: match &self.owner {
                Some(owner) => Some(
                    crate::state::AgentId::parse(owner.clone())
                        .map_err(|e| StoreError::Corrupt(e.to_string()))?,
                ),
                None => None,
            },
            lease_expires_at: self.lease_expires_at,
            blocked_on: match &self.blocked_on {
                Some(on) => Some(
                    BlockedOn::parse(on)
                        .ok_or_else(|| StoreError::Corrupt(format!("unknown blocker '{on}'")))?,
                ),
                None => None,
            },
            blocked_reason: self.blocked_reason.clone(),
            depends_on: match &self.depends_on {
                Some(dep) => Some(parse_card_id(dep)?),
                None => None,
            },
            attempts: u32::try_from(self.attempts)
                .map_err(|_| StoreError::Corrupt("attempts out of range".to_owned()))?,
            reopens: u32::try_from(self.reopens)
                .map_err(|_| StoreError::Corrupt("reopens out of range".to_owned()))?,
            version: u64::try_from(self.version)
                .map_err(|_| StoreError::Corrupt("version out of range".to_owned()))?,
            verified_at: self.verified_at,
            reviewed_by: match &self.reviewed_by {
                Some(name) => Some(
                    AgentId::parse(name.clone()).map_err(|e| StoreError::Corrupt(e.to_string()))?,
                ),
                None => None,
            },
            reviewed_at: self.reviewed_at,
            reviewed_version: match self.reviewed_version {
                Some(version) => {
                    Some(u64::try_from(version).map_err(|_| {
                        StoreError::Corrupt("review version out of range".to_owned())
                    })?)
                }
                None => None,
            },
            evidence: self.evidence.clone(),
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }

    pub(in crate::store) fn to_view(&self) -> Result<CardView, StoreError> {
        Ok(CardView::new(
            &self.to_card()?,
            self.project.clone(),
            self.title.clone(),
            self.body.clone(),
        ))
    }

    /// Build the view after a transition, moving the untouched prose fields.
    pub(in crate::store) fn into_view(self, card: &Card) -> CardView {
        CardView::new(card, self.project, self.title, self.body)
    }
}

pub(in crate::store) fn raw_from_row(row: &Row<'_>) -> rusqlite::Result<RawCard> {
    Ok(RawCard {
        id: row.get("id")?,
        project: row.get("project")?,
        title: row.get("title")?,
        body: row.get("body")?,
        state: row.get("state")?,
        owner: row.get("owner")?,
        lease_expires_at: row.get("lease_expires_at")?,
        blocked_on: row.get("blocked_on")?,
        blocked_reason: row.get("blocked_reason")?,
        depends_on: row.get("depends_on")?,
        attempts: row.get("attempts")?,
        reopens: row.get("reopens")?,
        version: row.get("version")?,
        verified_at: row.get("verified_at")?,
        reviewed_by: row.get("reviewed_by")?,
        reviewed_at: row.get("reviewed_at")?,
        reviewed_version: row.get("reviewed_version")?,
        evidence: row.get("evidence")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

pub(in crate::store) fn load_raw(
    conn: &Connection,
    id: &str,
) -> Result<Option<RawCard>, StoreError> {
    Ok(conn
        .query_row(&format!("{CARD_SELECT} WHERE c.id=?1"), [id], raw_from_row)
        .optional()?)
}

pub(in crate::store) fn current_version(
    conn: &Connection,
    id: &str,
) -> Result<Option<u64>, StoreError> {
    let version: Option<i64> = conn
        .query_row("SELECT version FROM cards WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(version.and_then(|v| u64::try_from(v).ok()))
}

pub(in crate::store) fn parse_state(raw: &str) -> Result<CardState, StoreError> {
    CardState::parse(raw).ok_or_else(|| StoreError::Corrupt(format!("unknown state '{raw}'")))
}

pub(in crate::store) fn parse_card_id(raw: &str) -> Result<CardId, StoreError> {
    CardId::parse(raw).map_err(|e| StoreError::Invalid(e.to_string()))
}

pub(in crate::store) fn is_constraint(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(e, _) if e.code == rusqlite::ErrorCode::ConstraintViolation
    )
}
