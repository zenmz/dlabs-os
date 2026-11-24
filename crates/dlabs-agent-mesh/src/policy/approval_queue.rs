use super::tokens::ApprovalTokens;
use crate::error::AgentMeshError;
use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub const EXPIRY_DAYS: i64 = 7;
pub const EXPIRY_SECONDS: i64 = EXPIRY_DAYS * 86400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedAction {
    pub sender: String,
    pub corr_id: String,
    pub thread_id: Option<String>,
    pub project_ref: ProjectRef,
    pub capability: String,
    pub args: Value,
    pub created_at: i64,
    pub deadline_at: Option<i64>,
    pub state: String, // "pending", "approved", "rejected", "expired", "completed"
}

/// Approval queue matching `App\AgentMesh\Inbound\ApprovalQueue`.
#[derive(Debug, Default)]
pub struct ApprovalQueue {
    items: RwLock<HashMap<(String, String), QueuedAction>>,
    tokens: Arc<ApprovalTokens>,
}

impl ApprovalQueue {
    pub fn new(tokens: Arc<ApprovalTokens>) -> Self {
        Self {
            items: RwLock::new(HashMap::new()),
            tokens,
        }
    }

    pub fn queue(&self, item: QueuedAction) -> Result<(), AgentMeshError> {
        let mut map = self
            .items
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        let key = (item.sender.clone(), item.corr_id.clone());
        map.insert(key, item);
        Ok(())
    }

    pub fn pending(&self) -> Vec<QueuedAction> {
        self.items
            .read()
            .map(|map| {
                map.values()
                    .filter(|item| item.state == "pending")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn approve(
        &self,
        sender: &str,
        corr_id: &str,
        now: i64,
    ) -> Result<String, AgentMeshError> {
        let mut map = self
            .items
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        let key = (sender.to_string(), corr_id.to_string());
        let item = match map.get_mut(&key) {
            Some(it) if it.state == "pending" => it,
            _ => return Err(AgentMeshError::Conflict("not_pending".to_string())),
        };

        item.state = "approved".to_string();
        let token = self
            .tokens
            .issue(sender, corr_id, &item.capability, &item.args, now);
        Ok(token)
    }

    pub fn reject(
        &self,
        sender: &str,
        corr_id: &str,
    ) -> Result<(), AgentMeshError> {
        let mut map = self
            .items
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        let key = (sender.to_string(), corr_id.to_string());
        let item = match map.get_mut(&key) {
            Some(it) if it.state == "pending" => it,
            _ => return Err(AgentMeshError::Conflict("not_pending".to_string())),
        };

        item.state = "rejected".to_string();
        Ok(())
    }

    pub fn expire_waiting(&self, now: i64) -> usize {
        let mut expired_count = 0;
        if let Ok(mut map) = self.items.write() {
            for item in map.values_mut() {
                let deadline = item.deadline_at.unwrap_or(item.created_at + EXPIRY_SECONDS);
                if item.state == "pending" && now >= deadline {
                    item.state = "expired".to_string();
                    expired_count += 1;
                }
            }
        }
        expired_count
    }
}
