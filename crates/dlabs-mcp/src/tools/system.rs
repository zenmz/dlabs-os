use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::text_arg;

/// `system.health_check`
pub struct SystemHealthCheckTool;

#[async_trait]
impl Tool for SystemHealthCheckTool {
    fn name(&self) -> &str {
        "system.health_check"
    }

    fn description(&self) -> &str {
        "Checks the operational health of all background daemons supervised by drunnerd, detects failed/dead units, and reports host resource utilization (RAM & disk)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "filter": {
                    "type": "string",
                    "description": "Filter for the returned daemon list ('all', 'running', 'failed'). Default: 'all'.",
                    "default": "all",
                    "enum": ["all", "running", "failed"]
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
        let mut status = ctx
            .backend()
            .daemons_status()
            .await
            .map_err(|e| ToolError::Execution(format!("Failed to check system health: {e}")))?;

        let flag = match text_arg(args, "filter").as_str() {
            "failed" => Some("is_failed"),
            "running" => Some("is_running"),
            _ => None,
        };
        if let Some(flag) = flag
            && let Some(daemons) = status.get_mut("daemons").and_then(Value::as_array_mut)
        {
            daemons.retain(|d| d.get(flag).and_then(Value::as_bool).unwrap_or(false));
        }

        Ok(ToolCallResult::json(&status))
    }
}

/// `system.restart_daemon`
pub struct SystemRestartDaemonTool;

#[async_trait]
impl Tool for SystemRestartDaemonTool {
    fn name(&self) -> &str {
        "system.restart_daemon"
    }

    fn description(&self) -> &str {
        "Safely restarts one background daemon unit (e.g. p2p, metrics, dcode) for autonomous self-healing, with audit logging."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "slug": {
                    "type": "string",
                    "description": "Slug of the daemon unit to restart (e.g. \"p2p\", \"metrics\", \"dcode\")."
                },
                "reason": {
                    "type": "string",
                    "description": "Reason or symptom that prompted the restart (e.g. \"P2P connection timeout\", \"High RSS memory leak\")."
                }
            },
            "required": ["slug"]
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let slug = text_arg(args, "slug").trim().to_string();
        if slug.is_empty() {
            return Err(ToolError::Validation(
                "Parameter \"slug\" is required.".to_string(),
            ));
        }

        let reason = match args.get("reason") {
            None | Some(Value::Null) => "Self-healing triggered by AI Agent".to_string(),
            Some(_) => text_arg(args, "reason"),
        };

        let result = ctx
            .backend()
            .restart_daemon(&slug, &reason)
            .await
            .map_err(|e| ToolError::Execution(format!("Failed to restart daemon '{slug}': {e}")))?;

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "slug": slug,
            "message": format!("Daemon unit '{slug}' restarted for self-healing."),
            "result": result
        })))
    }
}
