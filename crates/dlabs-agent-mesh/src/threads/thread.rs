use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThreadState {
    Live,
    Waiting,
    Closed,
}

impl ThreadState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Waiting => "waiting",
            Self::Closed => "closed",
        }
    }

    pub fn from_str_lossy(s: &str) -> Option<Self> {
        match s {
            "live" => Some(Self::Live),
            "waiting" => Some(Self::Waiting),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadTurn {
    pub id: i64,
    pub agent_thread_id: i64,
    pub turn: u32,
    pub sender: String,
    pub capability: String,
    pub question: String,
    pub answer: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentThread {
    pub id: i64,
    pub thread_id: String,
    pub opener: String,
    pub role: String, // "opener" | "participant"
    pub project_ref: ProjectRef,
    pub participants: Vec<String>,
    pub topic: String,
    pub max_turns: u32,
    pub max_wall_s: u64,
    pub state: String, // "live", "waiting", "closed"
    pub pending_actions: u32,
    pub close_reason: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}
