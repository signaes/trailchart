//! Agent tokens: generated once, stored hashed, revoked by handle or by agent.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use trailchart_state::{Actor, AgentId};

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
