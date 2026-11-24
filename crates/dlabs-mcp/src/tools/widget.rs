use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};

/// `widget.set_position`
pub struct WidgetSetPositionTool;

#[async_trait]
impl Tool for WidgetSetPositionTool {
    fn name(&self) -> &str {
        "widget.set_position"
    }

    fn description(&self) -> &str {
        "Moves one desktop widget (rail/overlay) to a given grid position. key format \"slug:id\" (e.g. \"ai-chat:panel\", \"metrics:cpu\"); use get_desktop_context to see existing keys. Grid is 24 columns (0-23) x 14 rows (0-13). The effect shows after the browser tab reloads."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "key": {
                    "type": "string",
                    "description": "Widget surface identity, format \"slug:id\"."
                },
                "col": {
                    "type": "integer",
                    "description": "Target column, 0-23."
                },
                "row": {
                    "type": "integer",
                    "description": "Target row, 0-13."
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
        let key = args
            .get("key")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if key.is_empty() {
            return Err(ToolError::Validation(
                "Provide the widget key, format \"slug:id\" (see get_desktop_context).".to_string(),
            ));
        }

        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot rearrange widgets.".to_string(),
            ));
        }

        let col = args.get("col").and_then(|v| v.as_i64()).unwrap_or(-1);
        let row = args.get("row").and_then(|v| v.as_i64()).unwrap_or(-1);

        if !(0..=23).contains(&col) || !(0..=13).contains(&row) {
            return Err(ToolError::Validation(
                "col/row outside the grid bounds (col 0-23, row 0-13).".to_string(),
            ));
        }

        let mut layout = ctx
            .get_setting("widgets.layout")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        let mut current_entry = layout
            .get(key)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        current_entry.insert("col".to_string(), json!(col));
        current_entry.insert("row".to_string(), json!(row));

        layout.insert(key.to_string(), Value::Object(current_entry));
        let new_layout = Value::Object(layout);

        ctx.set_setting("widgets.layout".to_string(), new_layout.clone());

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "layout": new_layout
        })))
    }
}

/// `widget.set_size`
pub struct WidgetSetSizeTool;

#[async_trait]
impl Tool for WidgetSetSizeTool {
    fn name(&self) -> &str {
        "widget.set_size"
    }

    fn description(&self) -> &str {
        "Resizes (colSpan/rowSpan) an overlay desktop widget (ai-chat, greeting), equivalent to resizing via the UI handle. key format \"slug:id\" (e.g. \"ai-chat:panel\"); use get_desktop_context to see existing keys and positions (col/row stay unchanged, only the size). Grid is 24 columns x 14 rows. The effect shows after the browser tab reloads."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "key": {
                    "type": "string",
                    "description": "Widget surface identity, format \"slug:id\"."
                },
                "colSpan": {
                    "type": "integer",
                    "description": "Width in grid cells, 1-24."
                },
                "rowSpan": {
                    "type": "integer",
                    "description": "Height in grid cells, 1-14."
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
        let key = args
            .get("key")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if key.is_empty() {
            return Err(ToolError::Validation(
                "Provide the widget key, format \"slug:id\" (see get_desktop_context).".to_string(),
            ));
        }

        if ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot resize widgets.".to_string(),
            ));
        }

        let col_span = args.get("colSpan").and_then(|v| v.as_i64()).unwrap_or(0);
        let row_span = args.get("rowSpan").and_then(|v| v.as_i64()).unwrap_or(0);

        if !(1..=24).contains(&col_span) || !(1..=14).contains(&row_span) {
            return Err(ToolError::Validation(
                "colSpan/rowSpan outside the grid bounds (colSpan 1-24, rowSpan 1-14).".to_string(),
            ));
        }

        let mut layout = ctx
            .get_setting("widgets.layout")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        let mut current_entry = layout
            .get(key)
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        current_entry.insert("colSpan".to_string(), json!(col_span));
        current_entry.insert("rowSpan".to_string(), json!(row_span));

        layout.insert(key.to_string(), Value::Object(current_entry));
        let new_layout = Value::Object(layout);

        ctx.set_setting("widgets.layout".to_string(), new_layout.clone());

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "layout": new_layout
        })))
    }
}
