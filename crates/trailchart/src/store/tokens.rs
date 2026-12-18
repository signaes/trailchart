//! Agent tokens: generated once, stored hashed, revoked by handle or by agent.

use crate::state::{Actor, AgentId};
use crate::store::db::Store;
use crate::store::error::StoreError;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// What a token is allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Behaves as one agent: claims, works, finishes. Cannot verify or override.
    Agent,
    /// Behaves as the human referee: verify, force-release, read everything.
    Human,
}

impl Scope {
    /// Every scope.
    pub const ALL: [Self; 2] = [Self::Agent, Self::Human];

    /// Stable wire value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Human => "human",
        }
    }

    /// Parse a wire value.
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// Who a presented token belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenIdentity {
    /// Actor to pass into the state machine.
    pub actor: Actor,
    /// What the token may do.
    pub scope: Scope,
    /// The one project an agent token is confined to; `None` spans the board.
    pub project: Option<String>,
}

impl TokenIdentity {
    /// The project this token is confined to, if any.
    ///
    /// A human token spans every project, and a token minted before the column
    /// existed is unbound: both answer `None`.
    pub fn bound_project(&self) -> Option<&str> {
        match self.scope {
            Scope::Human => None,
            Scope::Agent => self.project.as_deref(),
        }
    }

    /// Whether this identity may act on a card that lives in `project`.
    pub fn allows_project(&self, project: &str) -> bool {
        self.bound_project().is_none_or(|bound| bound == project)
    }
}

/// A token row without the hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenRow {
    /// Short identifier: the first 8 hex characters of the hash. A handle, not
    /// a secret — it names the row and cannot authenticate anything.
    pub handle: String,
    /// Agent name.
    pub agent: String,
    /// Scope.
    pub scope: String,
    /// The project an agent token is bound to; `None` means the whole board.
    pub project: Option<String>,
    /// Creation time, unix seconds.
    pub created_at: i64,
    /// Revocation time, if revoked.
    pub revoked_at: Option<i64>,
    /// True while the token is usable.
    pub active: bool,
}

/// The handle for a stored hash: its first 8 hex characters.
///
/// Long enough to tell rows apart in practice, short enough to type, and
/// useless as a credential because 192 bits of hash remain hidden.
pub fn handle(hash: &str) -> String {
    hash.chars().take(8).collect()
}

/// SHA-256 of the token, hex. Only this ever touches the database.
pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A fresh token: `tt_` plus 48 hex chars (192 bits).
pub fn generate_token() -> String {
    let a = uuid::Uuid::new_v4().simple().to_string();
    let b = uuid::Uuid::new_v4().simple().to_string();
    format!("tt_{}{}", &a[..24], &b[..24])
}

/// Build the identity a token with this scope acts as.
pub fn identity(agent: &str, scope: Scope, project: Option<&str>) -> Result<TokenIdentity, String> {
    let actor = match scope {
        Scope::Human => Actor::Human,
        Scope::Agent => Actor::Agent(
            AgentId::parse(agent)
                .map_err(|e| format!("agent name '{agent}' is not usable: {e}"))?,
        ),
    };
    // A human token ignores the column: it spans the board by definition.
    let project = match scope {
        Scope::Human => None,
        Scope::Agent => project.map(str::to_owned),
    };
    Ok(TokenIdentity {
        actor,
        scope,
        project,
    })
}

impl Store {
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
        identity(agent, scope, project).map_err(StoreError::Invalid)?;
        if scope == Scope::Human && project.is_some() {
            return Err(StoreError::Invalid(
                "a human token spans every project: drop --project (and $TT_PROJECT) for a human token".to_owned(),
            ));
        }
        if let Some(slug) = project {
            self.project_id(slug)?;
        }
        let token = generate_token();
        self.conn.execute(
            "INSERT INTO tokens (token_hash, agent, scope, project, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![hash_token(&token), agent, scope.as_str(), project, now],
        )?;
        Ok(token)
    }

    /// Revoke every active token for an agent.
    pub fn revoke_token(&mut self, agent: &str, now: i64) -> Result<usize, StoreError> {
        Ok(self.conn.execute(
            "UPDATE tokens SET revoked_at=?1 WHERE agent=?2 AND revoked_at IS NULL",
            rusqlite::params![now, agent],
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
                rusqlite::params![now, hashes[0]],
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
        let hash = hash_token(token);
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
        let identity = identity(&agent, scope, project.as_deref()).map_err(StoreError::Corrupt)?;
        Ok(Some(identity))
    }
}
