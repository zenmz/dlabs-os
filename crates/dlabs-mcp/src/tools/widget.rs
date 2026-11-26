use async_trait::async_trait;
use serde_json::{json, Map, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError};
use crate::tools::{backend_error, int_arg, text_arg};

/// Setting that holds the desktop widget grid layout, keyed by `slug:id`.
pub const WIDGET_LAYOUT_SETTING: &str = "widget_layout";

const MISSING_KEY: &str = "Provide the widget key, format \"slug:id\" (see get_desktop_context).";

/// Merges `fields` into the saved entry of `key`, so the other fields of an earlier move or resize are kept.
async fn merge_layout(ctx: &ToolContext, key: &str, fields: Map<String, Value>) -> Result<ToolCallResult, ToolError> {
    let backend = ctx.backend();
    let mut layout = match backend.setting(WIDGET_LAYOUT_SETTING).await {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let mut entry = match layout.remove(key) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    entry.extend(fields);
    layout.insert(key.to_string(), Value::Object(entry));
    let layout = Value::Object(layout);

    backend
        .put_setting(WIDGET_LAYOUT_SETTING, &layout)
        .await
        .map_err(backend_error)?;

    Ok(ToolCallResult::json(&json!({
        "ok": true,
        "layout": layout
    })))
}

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
        let key = text_arg(args, "key").trim().to_string();
        let col = int_arg(args, "col");
        let row = int_arg(args, "row");

        if key.is_empty() {
            return Err(ToolError::Validation(MISSING_KEY.to_string()));
        }
        if !(0..=23).contains(&col) || !(0..=13).contains(&row) {
            return Err(ToolError::Validation(
                "col/row outside the grid bounds (col 0-23, row 0-13).".to_string(),
            ));
        }

        let mut fields = Map::new();
        fields.insert("col".to_string(), json!(col));
        fields.insert("row".to_string(), json!(row));
        merge_layout(ctx, &key, fields).await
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
        let key = text_arg(args, "key").trim().to_string();
        let col_span = int_arg(args, "colSpan");
        let row_span = int_arg(args, "rowSpan");

        if key.is_empty() {
            return Err(ToolError::Validation(MISSING_KEY.to_string()));
        }
        if !(1..=24).contains(&col_span) || !(1..=14).contains(&row_span) {
            return Err(ToolError::Validation(
                "colSpan/rowSpan outside the grid bounds (colSpan 1-24, rowSpan 1-14).".to_string(),
            ));
        }

        let mut fields = Map::new();
        fields.insert("colSpan".to_string(), json!(col_span));
        fields.insert("rowSpan".to_string(), json!(row_span));
        merge_layout(ctx, &key, fields).await
    }
}
