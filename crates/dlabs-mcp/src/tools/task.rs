use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use serde_json::{json, Map, Value};

use crate::backend::{NewTask, TaskChanges, TaskQuery};
use crate::protocol::ToolCallResult;
use crate::tool::{carries_peer_data, Tool, ToolContext, ToolError, PEER_DATA_KEY};
use crate::tools::{backend_error, int_arg, iso_timestamp, text_arg, truthy_arg};

const PRIORITIES: [&str; 4] = ["low", "medium", "high", "urgent"];
const STATUSES: [&str; 4] = ["todo", "in_progress", "done", "archived"];

/// A free-form date as `YYYY-MM-DD`; `None` when it does not parse.
fn parse_due_date(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let date = NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .or_else(|| DateTime::parse_from_rfc3339(raw).ok().map(|d| d.date_naive()))
        .or_else(|| NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S").ok().map(|d| d.date()))
        .or_else(|| NaiveDate::parse_from_str(raw, "%d-%m-%Y").ok())
        .or_else(|| NaiveDate::parse_from_str(raw, "%Y/%m/%d").ok())?;
    Some(date.format("%Y-%m-%d").to_string())
}

/// A task row with its dates in the serialized model form (ISO-8601, `due_date` at midnight UTC).
pub(crate) fn task_json(row: &Value) -> Value {
    let mut task = row.clone();
    if let Some(obj) = task.as_object_mut() {
        for key in ["completed_at", "created_at", "updated_at"] {
            if let Some(v) = obj.get(key) {
                let iso = iso_timestamp(v);
                obj.insert(key.to_string(), iso);
            }
        }
        if let Some(due) = obj.get("due_date").and_then(Value::as_str).filter(|d| d.len() == 10) {
            let due = format!("{due}T00:00:00.000000Z");
            obj.insert("due_date".to_string(), Value::String(due));
        }
    }
    task
}

fn loose_text(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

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
        let title = text_arg(args, "title").trim().to_string();
        if title.is_empty() {
            return Err(ToolError::Validation("Field \"title\" is required.".to_string()));
        }

        let priority = args
            .get("priority")
            .and_then(Value::as_str)
            .filter(|p| PRIORITIES.contains(p))
            .unwrap_or("medium");
        let due_date = truthy_arg(args, "due_date")
            .then(|| parse_due_date(&text_arg(args, "due_date")))
            .flatten();
        let tags = match args.get("tags") {
            Some(Value::Array(items)) => Some(items.clone()),
            Some(Value::Object(map)) => Some(map.values().cloned().collect()),
            _ => None,
        };

        let mut metadata = Map::new();
        if ctx.tracked_taint() {
            metadata.insert(PEER_DATA_KEY.to_string(), json!(true));
        }
        metadata.insert("created_via".to_string(), json!("mcp_agent"));

        let task = ctx
            .backend()
            .create_task(NewTask {
                title,
                description: args.get("description").and_then(loose_text),
                priority: priority.to_string(),
                due_date,
                tags,
                metadata,
            })
            .await
            .map_err(backend_error)?;

        let task_title = task.get("title").and_then(Value::as_str).unwrap_or_default();
        let id = task.get("id").cloned().unwrap_or(Value::Null);
        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Task \"{task_title}\" created (ID: {id})."),
            "task": task_json(&task)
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
        let id = int_arg(args, "id");
        let peer = text_arg(args, "peer").trim().to_string();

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

        let instructions = args.get("instructions").and_then(loose_text);
        let delegation = ctx
            .backend()
            .delegate_task(id, &peer, instructions.as_deref())
            .await
            .map_err(backend_error)?;

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Task ID #{id} delegated to peer {}.", delegation.recipient_endpoint_id),
            "handover_id": delegation.handover_id,
            "recipient_endpoint_id": delegation.recipient_endpoint_id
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
        let filter = |key: &str| truthy_arg(args, key).then(|| text_arg(args, key));
        let limit = match int_arg(args, "limit") {
            0 => 20,
            n => n,
        }
        .clamp(1, 100) as usize;

        let page = ctx
            .backend()
            .list_tasks(TaskQuery { status: filter("status"), priority: filter("priority"), limit })
            .await
            .map_err(backend_error)?;
        if page.tasks.iter().any(carries_peer_data) {
            ctx.mark_tainted().await;
        }

        let tasks: Vec<Value> = page.tasks.iter().map(task_json).collect();
        Ok(ToolCallResult::json(&json!({
            "tasks": tasks,
            "summary": page.summary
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
        let id = int_arg(args, "id");
        if id == 0 {
            return Err(ToolError::Validation("Field \"id\" (task) is required.".to_string()));
        }

        let backend = ctx.backend();
        if backend.find_task(id).await.map_err(backend_error)?.is_none() {
            return Err(ToolError::NotFound(format!("Task with ID {id} not found.")));
        }

        let title = text_arg(args, "title").trim().to_string();
        let mut changes = TaskChanges {
            title: (!title.is_empty()).then_some(title),
            description: args.get("description").map(loose_text),
            priority: args
                .get("priority")
                .and_then(Value::as_str)
                .filter(|p| PRIORITIES.contains(p))
                .map(str::to_string),
            status: args
                .get("status")
                .and_then(Value::as_str)
                .filter(|s| STATUSES.contains(s))
                .map(str::to_string),
            peer_data: false,
        };
        let changed = changes.title.is_some()
            || changes.description.is_some()
            || changes.priority.is_some()
            || changes.status.is_some();

        let task = if changed {
            changes.peer_data = ctx.tracked_taint();
            backend.update_task(id, changes).await.map_err(backend_error)?
        } else {
            backend
                .find_task(id)
                .await
                .map_err(backend_error)?
                .ok_or_else(|| ToolError::NotFound(format!("Task with ID {id} not found.")))?
        };

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Task ID {id} updated."),
            "task": task_json(&task)
        })))
    }
}
