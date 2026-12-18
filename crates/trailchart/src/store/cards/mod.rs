//! The card aggregate: card reads and writes, project membership, and the
//! row mapping they share.

mod row;
mod transition;

pub(super) use row::{
    CARD_SELECT, RawCard, current_version, is_constraint, load_raw, parse_card_id, parse_state,
    raw_from_row,
};

use rusqlite::OptionalExtension;

use crate::protocol::{Board, CardView, Project};
use crate::state::{Actor, Card, CardEvent, EventKind};
use crate::store::db::Store;
use crate::store::error::StoreError;
use crate::store::events::insert_event;

impl Store {
    /// Create a card in `idle`, in an existing project.
    ///
    /// Titles are required; bodies are not. An unknown project is an error, not
    /// an invitation to create one: a typo must not fork the board.
    pub fn create(
        &mut self,
        project: &str,
        id: &str,
        title: &str,
        body: Option<&str>,
        now: i64,
    ) -> Result<CardView, StoreError> {
        self.create_as(project, id, title, body, &Actor::System, now)
    }

    /// Create a card and record who did it: creation is a transition too, and a
    /// history that starts at the first `claim` starts mid-sentence.
    pub fn create_as(
        &mut self,
        project: &str,
        id: &str,
        title: &str,
        body: Option<&str>,
        actor: &Actor,
        now: i64,
    ) -> Result<CardView, StoreError> {
        let card_id = parse_card_id(id)?;
        let project_id = self.project_id(project)?;
        let title = title.trim();
        if title.is_empty() {
            return Err(StoreError::Invalid("a card needs a title".to_owned()));
        }
        let card = Card::new(card_id, now);
        let result = self.conn.execute(
            "INSERT INTO cards (id, title, body, state, attempts, reopens, version,
                                created_at, updated_at, project_id)
             VALUES (?1, ?2, ?3, ?4, 0, 0, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                card.id.as_str(),
                title,
                body,
                card.state.as_str(),
                card.version as i64,
                card.created_at,
                card.updated_at,
                project_id
            ],
        );
        match result {
            Ok(_) => {
                // Version 0: the card's first version is 1, so the creation never
                // collides with a transition, and it sorts before all of them.
                let event = CardEvent {
                    seq: None,
                    card: card.id.clone(),
                    kind: EventKind::Created,
                    actor: actor.label(),
                    at: card.created_at,
                    from: crate::state::CardState::Idle,
                    to: crate::state::CardState::Idle,
                    reason: None,
                    version: 0,
                };
                insert_event(&self.conn, &format!("create:{}", card.id), &event)?;
                Ok(CardView::new(
                    &card,
                    project.to_owned(),
                    title.to_owned(),
                    body.map(str::to_owned),
                ))
            }
            Err(e) if is_constraint(&e) => {
                Err(StoreError::Duplicate(format!("card '{}'", card.id)))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// One card, or `None`.
    pub fn get(&self, id: &str) -> Result<Option<CardView>, StoreError> {
        match load_raw(&self.conn, id)? {
            Some(raw) => Ok(Some(raw.to_view()?)),
            None => Ok(None),
        }
    }

    /// Every card, or every card in one project, newest activity first.
    pub fn all(&self, project: Option<&str>) -> Result<Vec<CardView>, StoreError> {
        let sql = format!(
            "{CARD_SELECT} WHERE (?1 IS NULL OR p.slug = ?1) ORDER BY c.updated_at DESC, c.id"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([project], raw_from_row)?;
        let mut views = Vec::new();
        for row in rows {
            views.push(row?.to_view()?);
        }
        Ok(views)
    }

    /// The board, bucketed for a human. Reads only; does not reclaim leases.
    pub fn board(&self, project: Option<&str>, now: i64) -> Result<Board, StoreError> {
        Ok(Board::sort(self.all(project)?, now))
    }

    /// The projects on this board, with how many cards each holds.
    pub fn projects(&self) -> Result<Vec<Project>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT p.slug, p.title, COUNT(c.id)
             FROM projects p LEFT JOIN cards c ON c.project_id = p.id
             GROUP BY p.id ORDER BY p.slug",
        )?;
        let rows = stmt.query_map([], |row| {
            let cards: i64 = row.get(2)?;
            Ok(Project {
                slug: row.get(0)?,
                title: row.get(1)?,
                cards: u32::try_from(cards).unwrap_or(u32::MAX),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Add a project. Names become part of card ids, so they follow the same
    /// rules as card ids, and must be unique.
    pub fn create_project(
        &mut self,
        slug: &str,
        title: Option<&str>,
        now: i64,
    ) -> Result<Project, StoreError> {
        let slug = slug.trim();
        parse_card_id(slug).map_err(|_| {
            StoreError::Invalid(format!(
                "project name '{slug}' must be lowercase letters, digits or dashes"
            ))
        })?;
        let title = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or(slug);
        let result = self.conn.execute(
            "INSERT INTO projects (slug, title, created_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![slug, title, now],
        );
        match result {
            Ok(_) => Ok(Project {
                slug: slug.to_owned(),
                title: title.to_owned(),
                cards: 0,
            }),
            Err(e) if is_constraint(&e) => Err(StoreError::Duplicate(format!("project '{slug}'"))),
            Err(e) => Err(e.into()),
        }
    }

    /// Resolve a project slug to its row id.
    pub fn project_id(&self, slug: &str) -> Result<i64, StoreError> {
        self.conn
            .query_row("SELECT id FROM projects WHERE slug=?1", [slug], |row| {
                row.get(0)
            })
            .optional()?
            .ok_or_else(|| StoreError::NoProject(slug.to_owned()))
    }
}
