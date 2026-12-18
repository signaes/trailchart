//! Who acts on a card.

use std::fmt;

use crate::state::id::AgentId;

/// Who is acting on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// The human owner of the board: referee, not worker.
    Human,
    /// An agent, identified by the name it claims under.
    Agent(AgentId),
    /// The clock. Only [`settle`](crate::state::settle) produces it.
    System,
}

impl Actor {
    /// Stable label used in the event log: `human`, `system`, `agent:<id>`.
    pub fn label(&self) -> String {
        match self {
            Self::Human => "human".to_owned(),
            Self::System => "system".to_owned(),
            Self::Agent(id) => format!("agent:{id}"),
        }
    }

    /// The agent behind this actor, if any.
    pub fn agent(&self) -> Option<&AgentId> {
        match self {
            Self::Agent(id) => Some(id),
            _ => None,
        }
    }

    /// True for [`Actor::Human`].
    pub fn is_human(&self) -> bool {
        matches!(self, Self::Human)
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}
