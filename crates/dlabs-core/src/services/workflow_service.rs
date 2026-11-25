use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::activity_logger::WorkspaceActivityLogger;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowArtifactRecord {
    pub uuid: String,
    pub name: String,
    pub content: String,
    pub sha256_hash: String,
    pub size_bytes: usize,
    pub mime_type: Option<String>,
    pub workflow_uuid: Option<String>,
    pub step_id: Option<String>,
    pub task_id: Option<i64>,
    pub creator_name: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowInstance {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub current_step: usize,
    pub steps: Vec<Value>,
    pub initial_context: Option<Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct WorkflowService {
    workflows: Arc<RwLock<HashMap<String, WorkflowInstance>>>,
    artifacts: Arc<RwLock<HashMap<String, WorkflowArtifactRecord>>>,
    logger: Option<Arc<WorkspaceActivityLogger>>,
}

impl Default for WorkflowService {
    fn default() -> Self {
        Self::new(None)
    }
}

impl WorkflowService {
    pub fn new(logger: Option<Arc<WorkspaceActivityLogger>>) -> Self {
        Self {
            workflows: Arc::new(RwLock::new(HashMap::new())),
            artifacts: Arc::new(RwLock::new(HashMap::new())),
            logger,
        }
    }

    pub fn default_steps() -> Vec<Value> {
        vec![
            json!({ "step_id": "step-1", "title": "System Architecture", "role": "architect", "status": "in_progress" }),
            json!({ "step_id": "step-2", "title": "Backend Implementation", "role": "backend", "status": "pending" }),
            json!({ "step_id": "step-3", "title": "Frontend UI", "role": "frontend", "status": "pending" }),
            json!({ "step_id": "step-4", "title": "Quality Assurance", "role": "qa", "status": "pending" }),
        ]
    }

    pub fn create_workflow(
        &self,
        title: &str,
        description: Option<String>,
        initial_context: Option<Value>,
    ) -> WorkflowInstance {
        let uuid = uuid::Uuid::new_v4().to_string();
        let now = Utc::now();
        let instance = WorkflowInstance {
            uuid: uuid.clone(),
            title: title.to_string(),
            description,
            status: "active".to_string(),
            current_step: 0,
            steps: Self::default_steps(),
            initial_context,
            created_at: now,
            updated_at: now,
        };

        if let Ok(mut g) = self.workflows.write() {
            g.insert(uuid.clone(), instance.clone());
        }

        if let Some(logger) = &self.logger {
            logger.log(
                "workflow_created",
                "workflow",
                None,
                Some(uuid),
                "agent",
                "AI Assistant",
                format!("Created workflow '{title}'"),
                json!({}),
                "info",
                None,
            );
        }

        instance
    }

    pub fn get_workflow(&self, uuid: &str) -> Option<WorkflowInstance> {
        self.workflows.read().ok().and_then(|g| g.get(uuid).cloned())
    }

    pub fn list_workflows(&self, status: Option<&str>) -> Vec<WorkflowInstance> {
        self.workflows
            .read()
            .map(|g| {
                g.values()
                    .filter(|w| status.map(|s| w.status == s).unwrap_or(true))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn advance_workflow(
        &self,
        uuid: &str,
        summary: &str,
    ) -> Result<WorkflowInstance, String> {
        let mut workflows = self
            .workflows
            .write()
            .map_err(|_| "Failed to lock workflows".to_string())?;

        let wf = workflows
            .get_mut(uuid)
            .ok_or_else(|| format!("Workflow '{uuid}' not found"))?;

        if wf.status != "active" {
            return Err(format!("Workflow is not active (status: {})", wf.status));
        }

        let idx = wf.current_step;
        if idx < wf.steps.len()
            && let Some(step_obj) = wf.steps.get_mut(idx).and_then(|v| v.as_object_mut())
        {
            step_obj.insert("status".to_string(), json!("completed"));
            step_obj.insert("summary".to_string(), json!(summary));
        }

        wf.current_step += 1;
        if wf.current_step >= wf.steps.len() {
            wf.status = "completed".to_string();
        } else if let Some(step_obj) = wf
            .steps
            .get_mut(wf.current_step)
            .and_then(|v| v.as_object_mut())
        {
            step_obj.insert("status".to_string(), json!("in_progress"));
        }

        wf.updated_at = Utc::now();
        let res = wf.clone();

        if let Some(logger) = &self.logger {
            logger.log(
                "workflow_advanced",
                "workflow",
                None,
                Some(uuid.to_string()),
                "agent",
                "AI Assistant",
                format!("Advanced workflow '{uuid}' to step {}", wf.current_step),
                json!({ "summary": summary }),
                "info",
                None,
            );
        }

        Ok(res)
    }

    pub fn pause_workflow(&self, uuid: &str) -> Result<WorkflowInstance, String> {
        let mut workflows = self
            .workflows
            .write()
            .map_err(|_| "Failed to lock workflows".to_string())?;

        let wf = workflows
            .get_mut(uuid)
            .ok_or_else(|| format!("Workflow '{uuid}' not found"))?;

        wf.status = "paused".to_string();
        wf.updated_at = Utc::now();
        Ok(wf.clone())
    }

    pub fn resume_workflow(&self, uuid: &str) -> Result<WorkflowInstance, String> {
        let mut workflows = self
            .workflows
            .write()
            .map_err(|_| "Failed to lock workflows".to_string())?;

        let wf = workflows
            .get_mut(uuid)
            .ok_or_else(|| format!("Workflow '{uuid}' not found"))?;

        wf.status = "active".to_string();
        wf.updated_at = Utc::now();
        Ok(wf.clone())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store_artifact(
        &self,
        name: &str,
        content: &str,
        workflow_uuid: Option<String>,
        step_id: Option<String>,
        task_id: Option<i64>,
        creator_name: Option<String>,
        mime_type: Option<String>,
    ) -> WorkflowArtifactRecord {
        let mut hasher = Sha256::new();
        hasher.update(content.as_bytes());
        let hash = hex::encode(hasher.finalize());
        let size_bytes = content.len();

        let uuid = uuid::Uuid::new_v4().to_string();
        let record = WorkflowArtifactRecord {
            uuid: uuid.clone(),
            name: name.to_string(),
            content: content.to_string(),
            sha256_hash: hash,
            size_bytes,
            mime_type,
            workflow_uuid,
            step_id,
            task_id,
            creator_name: creator_name.unwrap_or_else(|| "AI Assistant".to_string()),
            created_at: Utc::now(),
        };

        if let Ok(mut g) = self.artifacts.write() {
            g.insert(uuid, record.clone());
        }

        record
    }

    pub fn get_artifact(&self, uuid: &str) -> Option<WorkflowArtifactRecord> {
        self.artifacts.read().ok().and_then(|g| g.get(uuid).cloned())
    }

    pub fn list_artifacts_for_workflow(&self, workflow_uuid: &str) -> Vec<WorkflowArtifactRecord> {
        self.artifacts
            .read()
            .map(|g| {
                g.values()
                    .filter(|a| a.workflow_uuid.as_deref() == Some(workflow_uuid))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
}
