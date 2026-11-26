use async_trait::async_trait;
use serde_json::{Value, json};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::text_arg;

/// `dsystem.list_items`
pub struct DSystemListItemsTool;

#[async_trait]
impl Tool for DSystemListItemsTool {
    fn name(&self) -> &str {
        "dsystem.list_items"
    }

    fn description(&self) -> &str {
        "List of widgets & plugins installed in this workspace, with their removable status."
    }

    fn input_schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<ToolCallResult, ToolError> {
        let items = ctx.backend().dsystem_items().await.map_err(ToolError::Execution)?;
        Ok(ToolCallResult::json(&items))
    }
}

/// `dsystem.uninstall`
pub struct DSystemUninstallTool;

#[async_trait]
impl Tool for DSystemUninstallTool {
    fn name(&self) -> &str {
        "dsystem.uninstall"
    }

    fn description(&self) -> &str {
        "DESTRUCTIVE — uninstall a widget/plugin (removes its files from disk; purge=true also drops its data). Requires confirm:true."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "type": { "type": "string", "description": "widget or plugin." },
                "slug": { "type": "string", "description": "Slug of the widget/plugin to uninstall." },
                "purge": { "type": "boolean", "description": "Default false. If true, its data is dropped before files are removed." },
                "confirm": { "type": "boolean", "description": "Must be true to confirm this destructive action." }
            },
            "required": ["type", "slug", "confirm"]
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let kind = text_arg(args, "type").trim().to_string();
        let slug = text_arg(args, "slug").trim().to_string();
        if kind != "widget" && kind != "plugin" {
            return Err(ToolError::Validation(format!("Invalid type: '{kind}'. Use widget or plugin.")));
        }
        let items = ctx.backend().dsystem_items().await.map_err(ToolError::Execution)?;
        let list = items.get(format!("{kind}s")).and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(item) = list.iter().find(|i| i.get("slug").and_then(Value::as_str) == Some(slug.as_str())) else {
            return Err(ToolError::Execution(format!("{kind} '{slug}' is not installed.")));
        };
        if !item.get("removable").and_then(Value::as_bool).unwrap_or(false) {
            return Err(ToolError::Execution(format!("'{slug}' is built in and cannot be uninstalled.")));
        }
        if !args.get("confirm").and_then(Value::as_bool).unwrap_or(false) {
            return Err(ToolError::Validation("This action is destructive. Set confirm:true to confirm execution.".into()));
        }
        let purge = args.get("purge").and_then(Value::as_bool).unwrap_or(false);
        ctx.backend().dsystem_uninstall(&kind, &slug, purge).await.map_err(ToolError::Execution)?;
        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "type": kind,
            "slug": slug,
            "message": format!("'{slug}' uninstalled."),
        })))
    }
}
