use crate::project_ref::ProjectRef;
use crate::refusal_reason::RefusalReason;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Inbound request evaluation payload matching `App\AgentMesh\Policy\PolicyRequest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyRequest {
    pub sender: String,
    pub project: ProjectRef,
    pub capability_id: String,
    pub kind: String, // "ask", "action", "assign"
    pub args: Value,
    pub thread_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDecision {
    Allow { repo_path: Option<String> },
    Queue { repo_path: Option<String> },
    Unavailable,
    Refuse(RefusalReason),
}

impl PolicyDecision {
    pub fn allow(repo_path: Option<String>) -> Self {
        Self::Allow { repo_path }
    }

    pub fn queue(repo_path: Option<String>) -> Self {
        Self::Queue { repo_path }
    }

    pub fn unavailable() -> Self {
        Self::Unavailable
    }

    pub fn refuse(reason: RefusalReason) -> Self {
        Self::Refuse(reason)
    }

    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow { .. })
    }

    pub fn is_queued(&self) -> bool {
        matches!(self, Self::Queue { .. })
    }
}
