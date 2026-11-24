use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceActivityRecord {
    pub id: i64,
    pub activity_type: String,
    pub entity_type: String,
    pub entity_id: Option<i64>,
    pub entity_uuid: Option<String>,
    pub actor_type: String,
    pub actor_name: String,
    pub actor_endpoint_id: Option<String>,
    pub summary: String,
    pub details: Value,
    pub severity: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceActivityLogger {
    records: Arc<RwLock<Vec<WorkspaceActivityRecord>>>,
    by_uuid: Arc<RwLock<HashMap<String, WorkspaceActivityRecord>>>,
}

impl WorkspaceActivityLogger {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log(
        &self,
        activity_type: impl Into<String>,
        entity_type: impl Into<String>,
        entity_id: Option<i64>,
        entity_uuid: Option<String>,
        actor_type: impl Into<String>,
        actor_name: impl Into<String>,
        summary: impl Into<String>,
        details: Value,
        severity: impl Into<String>,
        actor_endpoint_id: Option<String>,
    ) -> WorkspaceActivityRecord {
        let mut list = self.records.write().unwrap_or_else(|e| e.into_inner());
        let id = (list.len() as i64) + 1;
        let act_uuid = entity_uuid.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        let record = WorkspaceActivityRecord {
            id,
            activity_type: activity_type.into(),
            entity_type: entity_type.into(),
            entity_id,
            entity_uuid: Some(act_uuid.clone()),
            actor_type: actor_type.into(),
            actor_name: actor_name.into(),
            actor_endpoint_id,
            summary: summary.into(),
            details,
            severity: severity.into(),
            created_at: Utc::now(),
        };

        list.push(record.clone());

        if let Ok(mut map) = self.by_uuid.write() {
            map.insert(act_uuid, record.clone());
        }

        record
    }

    pub fn get_by_uuid(&self, uuid: &str) -> Option<WorkspaceActivityRecord> {
        self.by_uuid.read().ok().and_then(|g| g.get(uuid).cloned())
    }

    pub fn list(&self, limit: usize) -> Vec<WorkspaceActivityRecord> {
        self.records
            .read()
            .map(|g| g.iter().rev().take(limit).cloned().collect())
            .unwrap_or_default()
    }
}
