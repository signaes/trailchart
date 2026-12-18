//! SQLite persistence: cards, their event log, and agent tokens.
//!
//! One writer rule: only this type touches the database. The CLI and the HTTP
//! server both go through [`Store`], so the state machine is the only way a card
//! can change.

use std::path::Path;

use crate::state::{
    Actor, AgentId, BlockedOn, Card, CardEvent, CardId, CardState, Command, EventKind,
    apply as apply_command, approve_review, reject_review, settle as settle_card,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::protocol::{Board, CardView, Outcome, Project};
use crate::store::error::{StoreError, classify};
use crate::store::migrations;
use crate::store::tokens::{self, Scope, TokenIdentity, TokenRow};

/// Where cards land when the caller does not name a project.
pub const DEFAULT_PROJECT: &str = "main";

/// Every card read joins its project, so a view can name it.
const CARD_SELECT: &str = "SELECT c.*, p.slug AS project \
                          FROM cards c JOIN projects p ON p.id = c.project_id";

/// The database handle.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (or create) a database file, creating parent directories.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                StoreError::Invalid(format!("cannot create {}: {e}", parent.display()))
            })?;
        }
        Self::configure(Connection::open(path)?)
    }

    /// An in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::configure(Connection::open_in_memory()?)
    }

    fn configure(conn: Connection) -> Result<Self, StoreError> {
        // WAL keeps readers from blocking the single writer; the pragma returns
        // a row ("wal", or "memory" for in-memory databases), so read and drop it.
        let _: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        conn.execute_batch(
            "PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=5000;
             PRAGMA foreign_keys=ON;",
        )?;
        migrations::apply(&conn)?;
        Ok(Self { conn })
    }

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
            params![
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
                    from: CardState::Idle,
                    to: CardState::Idle,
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
            params![slug, title, now],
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
            params![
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
            card: CardView::new(
                next,
                raw.project.clone(),
                raw.title.clone(),
                raw.body.clone(),
            ),
            event: transition.event.into(),
            replayed: false,
        })
    }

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
            params![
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
            card: CardView::new(
                &next,
                raw.project.clone(),
                raw.title.clone(),
                raw.body.clone(),
            ),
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
            params![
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
            card: CardView::new(
                next,
                raw.project.clone(),
                raw.title.clone(),
                raw.body.clone(),
            ),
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
    ) -> Result<Vec<CardEvent>, StoreError> {
        let tx = self.conn.transaction()?;
        let raws = {
            let sql = format!(
                "{CARD_SELECT}
                 WHERE c.state='in_progress' AND c.lease_expires_at IS NOT NULL
                   AND c.lease_expires_at <= ?1 AND (?2 IS NULL OR p.slug = ?2)"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt.query_map(params![now, project], raw_from_row)?;
            let mut collected = Vec::new();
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
                params![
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
            params![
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

    /// Mint a token for an agent (or for the human), returning it once.
    ///
    /// `project` binds an agent token to one project; `None` leaves it spanning
    /// the board, which is what every token minted before the column existed is.
    /// A human token ignores it: a human spans every project by decision.
    pub fn add_token(
        &mut self,
        agent: &str,
        scope: Scope,
        project: Option<&str>,
        now: i64,
    ) -> Result<String, StoreError> {
        tokens::identity(agent, scope, project).map_err(StoreError::Invalid)?;
        if scope == Scope::Human && project.is_some() {
            return Err(StoreError::Invalid(
                "a human token spans every project: drop --project (and $TT_PROJECT) for a human token".to_owned(),
            ));
        }
        if let Some(slug) = project {
            self.project_id(slug)?;
        }
        let token = tokens::generate_token();
        self.conn.execute(
            "INSERT INTO tokens (token_hash, agent, scope, project, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                tokens::hash_token(&token),
                agent,
                scope.as_str(),
                project,
                now
            ],
        )?;
        Ok(token)
    }

    /// Revoke every active token for an agent.
    pub fn revoke_token(&mut self, agent: &str, now: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE tokens SET revoked_at=?1 WHERE agent=?2 AND revoked_at IS NULL",
            params![now, agent],
        )?)
    }

    /// Revoke exactly one token, named by its handle (a prefix of the hash).
    ///
    /// One leaked token must not force rotating the others, so this targets a
    /// row rather than an agent. A prefix that matches several rows is refused
    /// with the count instead of guessing, and revoking twice is a no-op.
    pub fn revoke_token_by_handle(&mut self, handle: &str, now: i64) -> Result<usize, StoreError> {
        let handle = handle.trim().to_ascii_lowercase();
        if handle.is_empty() || !handle.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(StoreError::Invalid(format!(
                "'{handle}' is not a token handle; `tt token ls` prints one (8 hex characters, not a secret)"
            )));
        }
        let mut stmt = self
            .conn
            .prepare("SELECT token_hash FROM tokens WHERE token_hash LIKE ?1 || '%'")?;
        let hashes: Vec<String> = stmt
            .query_map([&handle], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?;
        match hashes.len() {
            0 => Err(StoreError::NoToken(handle)),
            1 => Ok(self.conn.execute(
                "UPDATE tokens SET revoked_at=?1 WHERE token_hash=?2 AND revoked_at IS NULL",
                params![now, hashes[0]],
            )?),
            matches => Err(StoreError::Invalid(format!(
                "token handle '{handle}' matches {matches} tokens; use more characters"
            ))),
        }
    }

    /// Tokens without their secrets: a handle, who owns it, and where it applies.
    pub fn tokens(&self) -> Result<Vec<TokenRow>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT substr(token_hash, 1, 8), agent, scope, project, created_at, revoked_at
             FROM tokens ORDER BY created_at, token_hash",
        )?;
        let rows = stmt.query_map([], |row| {
            let revoked_at: Option<i64> = row.get(5)?;
            Ok(TokenRow {
                handle: row.get(0)?,
                agent: row.get(1)?,
                scope: row.get(2)?,
                project: row.get(3)?,
                created_at: row.get(4)?,
                revoked_at,
                active: revoked_at.is_none(),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// Resolve a presented token, or `None` if unknown or revoked.
    pub fn authenticate(&self, token: &str) -> Result<Option<TokenIdentity>, StoreError> {
        let hash = tokens::hash_token(token);
        let row: Option<(String, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT agent, scope, project FROM tokens
                 WHERE token_hash=?1 AND revoked_at IS NULL",
                [hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((agent, scope_raw, project)) = row else {
            return Ok(None);
        };
        let scope = Scope::parse(&scope_raw)
            .ok_or_else(|| StoreError::Corrupt(format!("unknown scope '{scope_raw}'")))?;
        let identity =
            tokens::identity(&agent, scope, project.as_deref()).map_err(StoreError::Corrupt)?;
        Ok(Some(identity))
    }
}

/// A row, before its strings are validated into domain types.
struct RawCard {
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
    fn to_card(&self) -> Result<Card, StoreError> {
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

    fn to_view(&self) -> Result<CardView, StoreError> {
        Ok(CardView::new(
            &self.to_card()?,
            self.project.clone(),
            self.title.clone(),
            self.body.clone(),
        ))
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

fn raw_from_row(row: &Row<'_>) -> rusqlite::Result<RawCard> {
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

fn load_raw(conn: &Connection, id: &str) -> Result<Option<RawCard>, StoreError> {
    Ok(conn
        .query_row(&format!("{CARD_SELECT} WHERE c.id=?1"), [id], raw_from_row)
        .optional()?)
}

fn current_version(conn: &Connection, id: &str) -> Result<Option<u64>, StoreError> {
    let version: Option<i64> = conn
        .query_row("SELECT version FROM cards WHERE id=?1", [id], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(version.and_then(|v| u64::try_from(v).ok()))
}

fn event_by_id(conn: &Connection, event_id: &str) -> Result<Option<CardEvent>, StoreError> {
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

fn insert_event(conn: &Connection, event_id: &str, event: &CardEvent) -> Result<(), StoreError> {
    conn.execute(
        "INSERT INTO card_events (event_id, card, kind, actor, at, from_state, to_state, reason, version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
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

fn parse_state(raw: &str) -> Result<CardState, StoreError> {
    CardState::parse(raw).ok_or_else(|| StoreError::Corrupt(format!("unknown state '{raw}'")))
}

fn parse_card_id(raw: &str) -> Result<CardId, StoreError> {
    CardId::parse(raw).map_err(|e| StoreError::Invalid(e.to_string()))
}

fn is_constraint(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(e, _) if e.code == rusqlite::ErrorCode::ConstraintViolation
    )
}
