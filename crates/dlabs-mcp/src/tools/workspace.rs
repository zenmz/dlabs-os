use async_trait::async_trait;
use serde_json::{json, Value};

use crate::backend::ActivityFilter;
use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::{backend_error, int_arg, iso_timestamp, text_arg, truthy_arg};

fn entity_icon(entity_type: &str) -> &'static str {
    match entity_type {
        "workflow" => "⚡",
        "task" => "📋",
        "artifact" => "📦",
        "p2p" => "🌐",
        _ => "📌",
    }
}

/// `workspace.audit_log`
pub struct WorkspaceAuditLogTool;

#[async_trait]
impl Tool for WorkspaceAuditLogTool {
    fn name(&self) -> &str {
        "workspace.audit_log"
    }

    fn description(&self) -> &str {
        "Reads the activity history and audit trail of workflows, task delegation, and multi-agent interactions."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "entity_type": {
                    "type": "string",
                    "description": "Optional entity type filter (\"workflow\", \"task\", \"artifact\", \"p2p\")"
                },
                "entity_uuid": {
                    "type": "string",
                    "description": "Optional filter by the UUID of a specific workflow, task, or artifact"
                },
                "actor_type": {
                    "type": "string",
                    "description": "Optional actor type filter (\"agent\", \"user\", \"system\")"
                },
                "severity": {
                    "type": "string",
                    "description": "Optional severity filter (\"info\", \"notice\", \"warning\", \"error\", \"success\")"
                },
                "limit": {
                    "type": "integer",
                    "description": "Maximum number of entries returned (default: 25, max: 100)"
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
            0 => 25,
            n => n.min(100),
        }
        .max(0) as usize;

        let records = ctx
            .backend()
            .activities(ActivityFilter {
                entity_type: filter("entity_type"),
                entity_uuid: filter("entity_uuid"),
                actor_type: filter("actor_type"),
                severity: filter("severity"),
                limit,
            })
            .await
            .map_err(backend_error)?;

        let field = |a: &Value, key: &str| a.get(key).cloned().unwrap_or(Value::Null);
        let text = |a: &Value, key: &str| a.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let mut timeline = Vec::with_capacity(records.len());
        let mut activities = Vec::with_capacity(records.len());
        for a in &records {
            let time = a
                .get("created_at")
                .and_then(Value::as_str)
                .filter(|t| t.len() >= 19)
                .map(|t| t[..19].replace('T', " "))
                .unwrap_or_else(|| "-".to_string());
            timeline.push(format!(
                "{time} {} [{}] {} (Status: {})",
                entity_icon(&text(a, "entity_type")),
                text(a, "actor_name"),
                text(a, "summary"),
                text(a, "severity"),
            ));
            activities.push(json!({
                "uuid": field(a, "uuid"),
                "activity_type": field(a, "activity_type"),
                "entity_type": field(a, "entity_type"),
                "entity_uuid": field(a, "entity_uuid"),
                "actor_type": field(a, "actor_type"),
                "actor_name": field(a, "actor_name"),
                "summary": field(a, "summary"),
                "severity": field(a, "severity"),
                "created_at": iso_timestamp(&field(a, "created_at")),
            }));
        }

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "total_retrieved": activities.len(),
            "timeline_text": timeline.join("\n"),
            "activities": activities
        })))
    }
}
