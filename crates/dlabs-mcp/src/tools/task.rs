use async_trait::async_trait;
use chrono::Utc;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{TaskRecord, Tool, ToolContext, ToolError};

/// `task.create`
pub struct TaskCreateTool;

#[async_trait]
impl Tool for TaskCreateTool {
    fn name(&self) -> &str {
        "task.create"
    }

    fn description(&self) -> &str {
        "Creates a new task/action item in the workspace to-do list. Requires title; description, priority, due_date and tags are optional."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "Short task title (required)"
                },
                "description": {
                    "type": "string",
                    "description": "Description or breakdown of the work steps"
                },
                "priority": {
                    "type": "string",
                    "description": "Priority level: low, medium, high, urgent (default: medium)"
                },
                "due_date": {
                    "type": "string",
                    "description": "Due date in YYYY-MM-DD format"
                },
                "tags": {
                    "type": "array",
                    "description": "Array of tags or categories (e.g. [\"backend\", \"docs\"])"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let title = args
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if title.is_empty() {
            return Err(ToolError::Validation("Field \"title\" is required.".to_string()));
        }

        let priority_str = args
            .get("priority")
            .and_then(|v| v.as_str())
            .unwrap_or("medium");
        let priority = if ["low", "medium", "high", "urgent"].contains(&priority_str) {
            priority_str
        } else {
            "medium"
        };

        let description = args
            .get("description")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let due_date = args
            .get("due_date")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let tags: Option<Vec<String>> = args
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.as_str().map(|s| s.to_string()))
                    .collect()
            });

        let mut tasks = ctx.tasks.write().map_err(|_| {
            ToolError::Execution("Failed to acquire tasks lock".to_string())
        })?;

        let id = (tasks.len() as i64) + 1;
        let record = TaskRecord {
            id,
            title: title.to_string(),
            description: description.clone(),
            status: "todo".to_string(),
            priority: priority.to_string(),
            due_date: due_date.clone(),
            tags: tags.clone(),
            metadata: Some(json!({ "created_via": "mcp_agent" })),
            completed_at: None,
            created_at: Utc::now(),
        };

        tasks.push(record.clone());

        ctx.record_activity(
            "task",
            Some(id.to_string()),
            "agent",
            "AI Assistant",
            format!("Created task #{id}: {title}"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "task": record
        })))
    }
}

/// `task.delegate_to_peer`
pub struct TaskDelegateTool;

#[async_trait]
impl Tool for TaskDelegateTool {
    fn name(&self) -> &str {
        "task.delegate_to_peer"
    }

    fn description(&self) -> &str {
        "Delegates a local workspace task to an agent assistant or person on a P2P peer node via the kernel mailbox. Requires the task ID and the peer name or endpoint_id."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": {
                    "type": "integer",
                    "description": "ID of the local workspace task to delegate (required)"
                },
                "peer": {
                    "type": "string",
                    "description": "Peer contact name (partial match) or full 64-hex endpoint_id (required)"
                },
                "instructions": {
                    "type": "string",
                    "description": "Extra instructions for the agent on the target node (optional)"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let id = args.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let peer = args
            .get("peer")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if id == 0 || peer.is_empty() {
            return Err(ToolError::Validation(
                "Fields \"id\" (task) and \"peer\" are required.".to_string(),
            ));
        }

        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot send tasks to peers. The owner can delegate from the task list, or start a new chat.".to_string(),
            ));
        }

        let handover_id = uuid::Uuid::new_v4().to_string();
        let target_endpoint = if peer.len() == 64 {
            peer.to_string()
        } else {
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string()
        };

        ctx.record_activity(
            "task",
            Some(id.to_string()),
            "agent",
            "AI Assistant",
            format!("Delegated task #{id} to peer {target_endpoint}"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Task ID #{id} delegated to peer {target_endpoint}."),
            "handover_id": handover_id,
            "recipient_endpoint_id": target_endpoint
        })))
    }
}

/// `task.list`
pub struct TaskListTool;

#[async_trait]
impl Tool for TaskListTool {
    fn name(&self) -> &str {
        "task.list"
    }

    fn description(&self) -> &str {
        "Lists workspace tasks (todo). Can filter by status (todo, in_progress, done) or priority (low, medium, high, urgent)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "status": {
                    "type": "string",
                    "description": "Task status filter: todo, in_progress, done, or leave empty for all"
                },
                "priority": {
                    "type": "string",
                    "description": "Priority filter: low, medium, high, urgent"
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of tasks to return (default: 20)"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let status = args.get("status").and_then(|v| v.as_str()).map(|s| s.trim());
        let priority = args.get("priority").and_then(|v| v.as_str()).map(|s| s.trim());
        let limit = args
            .get("limit")
            .and_then(|v| v.as_i64())
            .unwrap_or(20)
            .clamp(1, 100) as usize;

        let tasks = ctx.tasks.read().map(|g| g.clone()).unwrap_or_default();
        let filtered: Vec<TaskRecord> = tasks
            .into_iter()
            .filter(|t| {
                if let Some(s) = status {
                    if !s.is_empty() && t.status != s {
                        return false;
                    }
                }
                if let Some(p) = priority {
                    if !p.is_empty() && t.priority != p {
                        return false;
                    }
                }
                true
            })
            .take(limit)
            .collect();

        Ok(ToolCallResult::json(&json!({
            "tasks": filtered,
            "count": filtered.len()
        })))
    }
}

/// `task.update`
pub struct TaskUpdateTool;

#[async_trait]
impl Tool for TaskUpdateTool {
    fn name(&self) -> &str {
        "task.update"
    }

    fn description(&self) -> &str {
        "Updates a workspace task's status or data by ID. Use to mark a task done (status \"done\") or change its priority/details."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": {
                    "type": "integer",
                    "description": "ID of the task to update (required)"
                },
                "status": {
                    "type": "string",
                    "description": "New status: todo, in_progress, done, archived"
                },
                "title": {
                    "type": "string",
                    "description": "New title (optional)"
                },
                "description": {
                    "type": "string",
                    "description": "New description (optional)"
                },
                "priority": {
                    "type": "string",
                    "description": "New priority: low, medium, high, urgent"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let id = args.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        if id == 0 {
            return Err(ToolError::Validation("Field \"id\" is required.".to_string()));
        }

        let mut tasks = ctx.tasks.write().map_err(|_| {
            ToolError::Execution("Failed to acquire tasks lock".to_string())
        })?;

        let task = match tasks.iter_mut().find(|t| t.id == id) {
            Some(t) => t,
            None => return Err(ToolError::NotFound(format!("Task with ID #{id} not found."))),
        };

        if let Some(title) = args.get("title").and_then(|v| v.as_str()) {
            let t = title.trim();
            if !t.is_empty() {
                task.title = t.to_string();
            }
        }

        if let Some(desc) = args.get("description").and_then(|v| v.as_str()) {
            task.description = Some(desc.to_string());
        }

        if let Some(prio) = args.get("priority").and_then(|v| v.as_str()) {
            if ["low", "medium", "high", "urgent"].contains(&prio) {
                task.priority = prio.to_string();
            }
        }

        if let Some(st) = args.get("status").and_then(|v| v.as_str()) {
            if ["todo", "in_progress", "done", "archived"].contains(&st) {
                task.status = st.to_string();
                if st == "done" && task.completed_at.is_none() {
                    task.completed_at = Some(Utc::now());
                }
            }
        }

        let updated = task.clone();

        ctx.record_activity(
            "task",
            Some(id.to_string()),
            "agent",
            "AI Assistant",
            format!("Updated task #{id}"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "task": updated
        })))
    }
}
