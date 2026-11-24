use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::protocol::{ToolCallResult, ToolDefinition};

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("Validation error: {0}")]
    Validation(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Execution failed: {0}")]
    Execution(String),
    #[error("Peer data guardrail violation: {0}")]
    PeerDataGuardrail(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: i64,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub priority: String,
    pub due_date: Option<String>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<Value>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowArtifact {
    pub uuid: String,
    pub name: String,
    pub content: String,
    pub mime_type: Option<String>,
    pub step_id: Option<String>,
    pub task_id: Option<i64>,
    pub creator_name: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRecord {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub current_step: usize,
    pub steps: Vec<Value>,
    pub artifacts: Vec<WorkflowArtifact>,
    pub initial_context: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityRecord {
    pub id: i64,
    pub entity_type: String,
    pub entity_uuid: Option<String>,
    pub actor_type: String,
    pub actor_name: String,
    pub summary: String,
    pub severity: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ToolContext {
    pub settings: Arc<RwLock<HashMap<String, Value>>>,
    pub plugins: Arc<RwLock<Vec<String>>>,
    pub widgets: Arc<RwLock<Vec<String>>>,
    pub tasks: Arc<RwLock<Vec<TaskRecord>>>,
    pub workflows: Arc<RwLock<Vec<WorkflowRecord>>>,
    pub activities: Arc<RwLock<Vec<ActivityRecord>>>,
    pub tracked_taint: Arc<RwLock<bool>>,
    pub daemons: Arc<RwLock<Vec<Value>>>,
    pub p2p_ca_status: Arc<RwLock<Value>>,
    pub p2p_peers: Arc<RwLock<Vec<Value>>>,
    pub p2p_mailbox: Arc<RwLock<Value>>,
}

impl Default for ToolContext {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolContext {
    pub fn new() -> Self {
        let mut settings = HashMap::new();
        settings.insert(
            "desktop_theme".to_string(),
            Value::String("dark".to_string()),
        );
        settings.insert("desktop_background".to_string(), Value::Null);
        settings.insert("widgets.layout".to_string(), serde_json::json!({}));

        let default_daemons = vec![
            serde_json::json!({
                "slug": "p2p",
                "name": "P2P Daemon",
                "is_running": true,
                "is_failed": false,
            }),
            serde_json::json!({
                "slug": "metrics",
                "name": "Metrics Daemon",
                "is_running": true,
                "is_failed": false,
            }),
            serde_json::json!({
                "slug": "dcode",
                "name": "DCode Daemon",
                "is_running": true,
                "is_failed": false,
            }),
        ];

        let default_ca_status = serde_json::json!({
            "founder": true,
            "ca_public_key": "ca_pk_test_sample",
            "node_certificate": "sample_cert",
            "trusted_cas_count": 1,
            "is_valid": true,
        });

        let default_peers = vec![
            serde_json::json!({
                "endpoint_id": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "name": "Architect Node",
                "role": "architect",
                "online": true,
            }),
            serde_json::json!({
                "endpoint_id": "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210",
                "name": "QA Node",
                "role": "qa",
                "online": false,
            }),
        ];

        let default_mailbox = serde_json::json!({
            "outbox_queue_count": 0,
            "pending_inbox_count": 0,
            "disk_capacity_bytes": 104857600,
            "health_status": "healthy",
        });

        Self {
            settings: Arc::new(RwLock::new(settings)),
            plugins: Arc::new(RwLock::new(vec![
                "dsystem".to_string(),
                "dwebenv".to_string(),
                "dcode".to_string(),
            ])),
            widgets: Arc::new(RwLock::new(vec![
                "ai-chat".to_string(),
                "metrics".to_string(),
            ])),
            tasks: Arc::new(RwLock::new(Vec::new())),
            workflows: Arc::new(RwLock::new(Vec::new())),
            activities: Arc::new(RwLock::new(Vec::new())),
            tracked_taint: Arc::new(RwLock::new(false)),
            daemons: Arc::new(RwLock::new(default_daemons)),
            p2p_ca_status: Arc::new(RwLock::new(default_ca_status)),
            p2p_peers: Arc::new(RwLock::new(default_peers)),
            p2p_mailbox: Arc::new(RwLock::new(default_mailbox)),
        }
    }

    pub fn is_tainted(&self) -> bool {
        self.tracked_taint
            .read()
            .map(|g| *g)
            .unwrap_or(false)
    }

    pub fn set_tainted(&self, tainted: bool) {
        if let Ok(mut g) = self.tracked_taint.write() {
            *g = tainted;
        }
    }

    pub fn get_setting(&self, key: &str) -> Option<Value> {
        self.settings.read().ok().and_then(|g| g.get(key).cloned())
    }

    pub fn set_setting(&self, key: String, value: Value) {
        if let Ok(mut g) = self.settings.write() {
            g.insert(key, value);
        }
    }

    pub fn record_activity(
        &self,
        entity_type: impl Into<String>,
        entity_uuid: Option<String>,
        actor_type: impl Into<String>,
        actor_name: impl Into<String>,
        summary: impl Into<String>,
        severity: impl Into<String>,
    ) {
        if let Ok(mut g) = self.activities.write() {
            let next_id = (g.len() as i64) + 1;
            g.push(ActivityRecord {
                id: next_id,
                entity_type: entity_type.into(),
                entity_uuid,
                actor_type: actor_type.into(),
                actor_name: actor_name.into(),
                summary: summary.into(),
                severity: severity.into(),
                created_at: Utc::now(),
            });
        }
    }
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn input_schema(&self) -> Value;
    fn is_read_only(&self) -> bool;
    fn is_allowed_with_peer_data(&self) -> bool;

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: self.input_schema(),
        }
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError>;
}
