use crate::refusal_reason::RefusalReason;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Result of `invoke()` or of a peer request matching `App\AgentMesh\Registry\AgentResult`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentResult {
    pub status: String,
    pub corr_id: String,
    pub result: Option<Value>,
    pub reason: Option<RefusalReason>,
}

impl AgentResult {
    pub fn answered(corr_id: impl Into<String>, result: Value) -> Self {
        Self {
            status: "answered".to_string(),
            corr_id: corr_id.into(),
            result: Some(result),
            reason: None,
        }
    }

    pub fn done(corr_id: impl Into<String>, result: Option<Value>) -> Self {
        Self {
            status: "done".to_string(),
            corr_id: corr_id.into(),
            result,
            reason: None,
        }
    }

    pub fn pending(corr_id: impl Into<String>) -> Self {
        Self {
            status: "pending".to_string(),
            corr_id: corr_id.into(),
            result: None,
            reason: None,
        }
    }

    pub fn unavailable(corr_id: impl Into<String>) -> Self {
        Self {
            status: "unavailable".to_string(),
            corr_id: corr_id.into(),
            result: None,
            reason: None,
        }
    }

    pub fn refused(corr_id: impl Into<String>, reason: RefusalReason) -> Self {
        Self {
            status: "denied".to_string(),
            corr_id: corr_id.into(),
            result: None,
            reason: Some(reason),
        }
    }

    pub fn failed(corr_id: impl Into<String>, reason: Option<RefusalReason>) -> Self {
        Self {
            status: "failed".to_string(),
            corr_id: corr_id.into(),
            result: None,
            reason,
        }
    }

    pub fn is_final(&self) -> bool {
        matches!(
            self.status.as_str(),
            "answered" | "denied" | "unavailable" | "closed" | "done" | "rejected" | "failed"
        )
    }
}
