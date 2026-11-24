use super::message::{TaskAssignPayload, TaskKind, TaskStatus};
use crate::error::AgentMeshError;
use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::RwLock;

/// Task in the assignee's local inbox matching `agent_task_inbox`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTaskInbox {
    pub id: i64,
    pub project_key: String,
    pub task_ref: String,
    pub kind: String,
    pub title: String,
    pub description: Option<String>,
    pub due: Option<i64>,
    pub repo_hint: Option<String>,
    pub assigner: String,
    pub state: String, // "review", "accepted", "rejected", "pending_handover"
    pub seq: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Task in the assigner's local outbox matching `agent_task_outbox`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTaskOutbox {
    pub id: i64,
    pub assignee: String,
    pub project_key: String,
    pub task_ref: String,
    pub kind: String,
    pub title: String,
    pub last_status: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Task inbox & outbox manager matching `App\AgentMesh\Tasks\TaskInbox`.
#[derive(Debug, Default)]
pub struct TaskInbox {
    inbox: RwLock<HashMap<i64, AgentTaskInbox>>,
    outbox: RwLock<HashMap<i64, AgentTaskOutbox>>,
    next_inbox_id: RwLock<i64>,
    next_outbox_id: RwLock<i64>,
}

impl TaskInbox {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn assign(
        &self,
        assignee: impl Into<String>,
        project_ref: &ProjectRef,
        task_ref: impl Into<String>,
        kind: TaskKind,
        title: impl Into<String>,
        now: i64,
    ) -> Result<AgentTaskOutbox, AgentMeshError> {
        let mut id_lock = self
            .next_outbox_id
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        *id_lock += 1;
        let id = *id_lock;

        let outbox_task = AgentTaskOutbox {
            id,
            assignee: assignee.into(),
            project_key: project_ref.key(),
            task_ref: task_ref.into(),
            kind: kind.as_str().to_string(),
            title: title.into(),
            last_status: Some("assigned".to_string()),
            created_at: now,
            updated_at: now,
        };

        if let Ok(mut map) = self.outbox.write() {
            map.insert(id, outbox_task.clone());
        }

        Ok(outbox_task)
    }

    pub fn receive_assign(
        &self,
        payload: TaskAssignPayload,
        now: i64,
    ) -> Result<AgentTaskInbox, AgentMeshError> {
        let project_key = payload.project_ref.key();

        let mut inbox_map = self
            .inbox
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        // Check if task already exists for this (project_key, task_ref)
        if let Some(existing) = inbox_map
            .values_mut()
            .find(|t| t.project_key == project_key && t.task_ref == payload.task_ref)
        {
            if existing.assigner == payload.assigned_by {
                // Idempotent retry: re-ack existing task
                existing.updated_at = now;
                return Ok(existing.clone());
            } else if payload.assigned_by == payload.project_ref.creator {
                // Creator handover: applied directly
                existing.assigner = payload.assigned_by;
                existing.state = "review".to_string();
                existing.seq = 0;
                existing.updated_at = now;
                return Ok(existing.clone());
            } else {
                // Other sender: mark pending_handover
                existing.state = "pending_handover".to_string();
                existing.updated_at = now;
                return Ok(existing.clone());
            }
        }

        let mut id_lock = self
            .next_inbox_id
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;
        *id_lock += 1;
        let id = *id_lock;

        let inbox_task = AgentTaskInbox {
            id,
            project_key,
            task_ref: payload.task_ref,
            kind: payload.kind.as_str().to_string(),
            title: payload.title,
            description: payload.description,
            due: payload.due,
            repo_hint: payload.repo_hint,
            assigner: payload.assigned_by,
            state: "review".to_string(),
            seq: 0,
            created_at: now,
            updated_at: now,
        };

        inbox_map.insert(id, inbox_task.clone());
        Ok(inbox_task)
    }

    pub fn accept(&self, id: i64, now: i64) -> bool {
        if let Ok(mut map) = self.inbox.write()
            && let Some(task) = map.get_mut(&id)
            && task.state == "review"
        {
            task.state = "accepted".to_string();
            task.updated_at = now;
            return true;
        }
        false
    }

    pub fn reject(&self, id: i64, now: i64) -> bool {
        if let Ok(mut map) = self.inbox.write()
            && let Some(task) = map.get_mut(&id)
            && (task.state == "review" || task.state == "accepted")
        {
            task.state = "rejected".to_string();
            task.updated_at = now;
            return true;
        }
        false
    }

    pub fn decide_handover(&self, id: i64, confirm: bool, now: i64) -> bool {
        if let Ok(mut map) = self.inbox.write()
            && let Some(task) = map.get_mut(&id)
            && task.state == "pending_handover"
        {
            if confirm {
                task.state = "review".to_string();
            } else {
                task.state = "rejected".to_string();
            }
            task.updated_at = now;
            return true;
        }
        false
    }

    pub fn report_status(&self, id: i64, status: TaskStatus, now: i64) -> bool {
        if let Ok(mut map) = self.inbox.write()
            && let Some(task) = map.get_mut(&id)
            && task.state == "accepted"
        {
            task.seq += 1;
            task.updated_at = now;
            // Status could also update local tracking
            let _ = status;
            return true;
        }
        false
    }

    pub fn list_inbox(&self) -> Vec<AgentTaskInbox> {
        let map = match self.inbox.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };
        let mut list: Vec<AgentTaskInbox> = map.values().cloned().collect();
        list.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
        list
    }

    pub fn list_outbox(&self) -> Vec<AgentTaskOutbox> {
        let map = match self.outbox.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };
        let mut list: Vec<AgentTaskOutbox> = map.values().cloned().collect();
        list.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
        list
    }
}
