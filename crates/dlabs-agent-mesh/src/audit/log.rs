use super::entry::AuditEntry;
use crate::error::AgentMeshError;
use std::collections::HashMap;
use std::sync::RwLock;

/// Audit log matching `App\AgentMesh\Audit\AgentAuditLog`.
#[derive(Debug, Default)]
pub struct AgentAuditLog {
    entries: RwLock<Vec<AuditEntry>>,
}

impl AgentAuditLog {
    pub const MAX_ENTRIES: usize = 100_000;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, mut entry: AuditEntry) -> Result<AuditEntry, AgentMeshError> {
        let mut list = self
            .entries
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        entry.id = Some((list.len() + 1) as i64);
        list.push(entry.clone());

        if list.len() > Self::MAX_ENTRIES {
            list.remove(0);
        }

        Ok(entry)
    }

    pub fn complete(
        &self,
        sender: &str,
        corr_id: &str,
        owner_decision: Option<&str>,
        result: Option<serde_json::Value>,
        summary: Option<&str>,
        tools: Option<Vec<String>>,
        cost: Option<f64>,
    ) {
        if let Ok(mut list) = self.entries.write()
            && let Some(entry) = list.iter_mut().rev().find(|e| {
                e.sender == sender && e.corr_id.as_deref() == Some(corr_id)
            })
        {
            if let Some(od) = owner_decision {
                entry.owner_decision = Some(od.to_string());
            }
            if let Some(res) = result {
                entry.result = Some(res);
            }
            if let Some(s) = summary {
                entry.summary = Some(s.to_string());
            }
            if let Some(t) = tools {
                entry.tools = Some(t);
            }
            if let Some(c) = cost {
                entry.cost = Some(c);
            }
        }
    }

    pub fn recent(&self, filters: HashMap<String, String>, limit: usize) -> Vec<AuditEntry> {
        let list = match self.entries.read() {
            Ok(l) => l,
            Err(_) => return Vec::new(),
        };

        list.iter()
            .rev()
            .filter(|e| {
                if let Some(sender) = filters.get("sender")
                    && &e.sender != sender
                {
                    return false;
                }
                if let Some(cap) = filters.get("capability")
                    && e.capability.as_deref() != Some(cap)
                {
                    return false;
                }
                if let Some(decision) = filters.get("decision")
                    && &e.decision != decision
                {
                    return false;
                }
                if let Some(thread_id) = filters.get("thread_id")
                    && e.thread_id.as_deref() != Some(thread_id)
                {
                    return false;
                }
                true
            })
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn prune(&self, older_than: i64) -> usize {
        let mut pruned = 0;
        if let Ok(mut list) = self.entries.write() {
            let before = list.len();
            list.retain(|e| e.time >= older_than || e.owner_decision.is_some());
            pruned = before - list.len();
        }
        pruned
    }
}
