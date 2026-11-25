use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::p2p_agent_service::P2pAgentService;
use super::p2p_service::P2pService;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskHandoverRecord {
    pub handover_id: String,
    pub task_id: i64,
    pub sender_endpoint_id: String,
    pub recipient_endpoint_id: String,
    pub instructions: Option<String>,
    pub status: String,
    pub workflow_meta: Option<Value>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct P2pTaskHandoverService {
    p2p: Arc<P2pService>,
    agent: Arc<P2pAgentService>,
    handovers: Arc<RwLock<HashMap<String, TaskHandoverRecord>>>,
}

impl P2pTaskHandoverService {
    pub fn new(p2p: Arc<P2pService>, agent: Arc<P2pAgentService>) -> Self {
        Self {
            p2p,
            agent,
            handovers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn delegate_task(
        &self,
        task_id: i64,
        peer_name_or_id: &str,
        instructions: Option<String>,
        workflow_meta: Option<Value>,
    ) -> Result<TaskHandoverRecord, String> {
        let resolved = self
            .agent
            .resolve_contact(peer_name_or_id)
            .map(|c| c.endpoint_id)
            .unwrap_or_else(|| peer_name_or_id.to_string());

        if resolved.len() != 64 || !resolved.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!(
                "Contact or endpoint_id '{peer_name_or_id}' is not valid (must resolve to 64-hex)."
            ));
        }

        let self_endpoint = self.p2p.endpoint_id();
        if resolved == self_endpoint {
            return Err("Cannot delegate a task to this node itself.".to_string());
        }

        let handover_id = uuid::Uuid::new_v4().to_string();
        let record = TaskHandoverRecord {
            handover_id: handover_id.clone(),
            task_id,
            sender_endpoint_id: self_endpoint,
            recipient_endpoint_id: resolved,
            instructions,
            status: "pending".to_string(),
            workflow_meta,
            created_at: Utc::now(),
        };

        if let Ok(mut g) = self.handovers.write() {
            g.insert(handover_id, record.clone());
        }

        Ok(record)
    }

    pub fn get_handover(&self, handover_id: &str) -> Option<TaskHandoverRecord> {
        self.handovers
            .read()
            .ok()
            .and_then(|g| g.get(handover_id).cloned())
    }

    pub fn list_handovers(&self) -> Vec<TaskHandoverRecord> {
        self.handovers
            .read()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn update_handover_status(&self, handover_id: &str, status: &str) -> bool {
        if let Ok(mut g) = self.handovers.write()
            && let Some(record) = g.get_mut(handover_id)
        {
            record.status = status.to_string();
            return true;
        }
        false
    }
}
