use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Audit log entry matching `agent_audit_log` table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: Option<i64>,
    pub time: i64,
    pub sender: String,
    pub project_key: Option<String>,
    pub project_ref: Option<ProjectRef>,
    pub thread_id: Option<String>,
    pub corr_id: Option<String>,
    pub kind: String, // "ask", "action", "roster", "reply", "task"
    pub capability: Option<String>,
    pub input: Option<String>,
    pub decision: String, // "allowed", "queued", "denied", "rejected", "dropped"
    pub reason: Option<String>,
    pub owner_decision: Option<String>, // "approved", "rejected"
    pub result: Option<Value>,
    pub summary: Option<String>,
    pub tools: Option<Vec<String>>,
    pub cost: Option<f64>,
}
