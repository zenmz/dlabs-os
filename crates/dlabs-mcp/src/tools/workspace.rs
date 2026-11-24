use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{ActivityRecord, Tool, ToolContext, ToolError};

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
        let entity_type = args.get("entity_type").and_then(|v| v.as_str()).map(|s| s.trim());
        let entity_uuid = args.get("entity_uuid").and_then(|v| v.as_str()).map(|s| s.trim());
        let actor_type = args.get("actor_type").and_then(|v| v.as_str()).map(|s| s.trim());
        let severity = args.get("severity").and_then(|v| v.as_str()).map(|s| s.trim());
        let limit = args
            .get("limit")
            .and_then(|v| v.as_i64())
            .unwrap_or(25)
            .clamp(1, 100) as usize;

        let activities = ctx.activities.read().map(|g| g.clone()).unwrap_or_default();

        let filtered: Vec<ActivityRecord> = activities
            .into_iter()
            .rev()
            .filter(|a| {
                if let Some(et) = entity_type {
                    if !et.is_empty() && a.entity_type != et {
                        return false;
                    }
                }
                if let Some(eu) = entity_uuid {
                    if !eu.is_empty() && a.entity_uuid.as_deref() != Some(eu) {
                        return false;
                    }
                }
                if let Some(at) = actor_type {
                    if !at.is_empty() && a.actor_type != at {
                        return false;
                    }
                }
                if let Some(sev) = severity {
                    if !sev.is_empty() && a.severity != sev {
                        return false;
                    }
                }
                true
            })
            .take(limit)
            .collect();

        let timeline_lines: Vec<String> = filtered
            .iter()
            .map(|a| {
                let time = a.created_at.format("%Y-%m-%d %H:%M:%S");
                format!("{time} [{}] {} (Status: {})", a.actor_name, a.summary, a.severity)
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "activities": filtered,
            "timeline": timeline_lines,
            "count": timeline_lines.len()
        })))
    }
}
