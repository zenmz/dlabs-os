#![allow(clippy::result_large_err)]

use dlabs_plugin_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemInfo {
    #[serde(rename = "type")]
    pub item_type: String,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    pub backend: Option<String>,
    #[serde(rename = "hasMigrations")]
    pub has_migrations: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryResponse {
    pub plugins: Vec<ItemInfo>,
    pub widgets: Vec<ItemInfo>,
    #[serde(rename = "self")]
    pub self_slug: String,
}

fn get_inventory() -> InventoryResponse {
    let plugins = vec![
        ItemInfo {
            item_type: "plugin".to_string(),
            slug: "dnote".to_string(),
            name: "DNote".to_string(),
            description: "Catatan Markdown pribadi: folder bertingkat, sematkan, pencarian."
                .to_string(),
            icon: Some("notebook-pen".to_string()),
            backend: Some("DNote".to_string()),
            has_migrations: true,
            removable: true,
        },
        ItemInfo {
            item_type: "plugin".to_string(),
            slug: "dcontainer".to_string(),
            name: "DContainer".to_string(),
            description: "Kontainer Docker lokal untuk workspace.".to_string(),
            icon: Some("container".to_string()),
            backend: Some("DContainer".to_string()),
            has_migrations: false,
            removable: true,
        },
        ItemInfo {
            item_type: "plugin".to_string(),
            slug: "dcode-server".to_string(),
            name: "Code Server".to_string(),
            description: "VS Code lengkap di dalam workspace lewat code-server.".to_string(),
            icon: Some("app-window".to_string()),
            backend: Some("DCodeServer".to_string()),
            has_migrations: false,
            removable: true,
        },
        ItemInfo {
            item_type: "plugin".to_string(),
            slug: "dsystem".to_string(),
            name: "DSystem".to_string(),
            description: "Pusat Sistem — kelola widget & plugin workspace.".to_string(),
            icon: Some("settings".to_string()),
            backend: Some("DSystem".to_string()),
            has_migrations: false,
            removable: false,
        },
        ItemInfo {
            item_type: "plugin".to_string(),
            slug: "dcalendar".to_string(),
            name: "DCalendar".to_string(),
            description: "Personal calendar: events, recurrence, reminders.".to_string(),
            icon: Some("calendar-check".to_string()),
            backend: Some("DCalendar".to_string()),
            has_migrations: true,
            removable: false,
        },
        ItemInfo {
            item_type: "plugin".to_string(),
            slug: "dchat".to_string(),
            name: "DChat".to_string(),
            description: "Chat P2P antar DLabsOS di atas core communication (iroh).".to_string(),
            icon: Some("message-circle".to_string()),
            backend: Some("DChat".to_string()),
            has_migrations: true,
            removable: false,
        },
    ];

    let widgets = vec![
        ItemInfo {
            item_type: "widget".to_string(),
            slug: "greeting".to_string(),
            name: "Greeting".to_string(),
            description: "Greeting and daily quote".to_string(),
            icon: Some("sparkles".to_string()),
            backend: None,
            has_migrations: false,
            removable: false,
        },
        ItemInfo {
            item_type: "widget".to_string(),
            slug: "metrics".to_string(),
            name: "Metrics".to_string(),
            description: "Host metrics widget".to_string(),
            icon: Some("activity".to_string()),
            backend: None,
            has_migrations: false,
            removable: false,
        },
        ItemInfo {
            item_type: "widget".to_string(),
            slug: "dcalendar-today".to_string(),
            name: "DCalendar Today".to_string(),
            description: "Today card for DCalendar".to_string(),
            icon: Some("calendar".to_string()),
            backend: Some("DCalendar".to_string()),
            has_migrations: false,
            removable: false,
        },
    ];

    InventoryResponse {
        plugins,
        widgets,
        self_slug: "dsystem".to_string(),
    }
}

/// GET /items
fn items_handler(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&get_inventory()))
}

/// GET /rebuild/status
fn rebuild_status_handler(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "state": "idle" })))
}

/// GET /updates
fn updates_handler(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({
        "repos": ["core", "plugin:DNote", "plugin:DContainer"],
        "auto": false,
        "last_run": Value::Null,
    })))
}

#[derive(Debug, Deserialize)]
struct UpdatesSettingsPayload {
    auto: bool,
}

/// PUT /updates/settings
fn updates_settings_handler(req: Request) -> Result<Response, ApiError> {
    let payload: UpdatesSettingsPayload = req.json()?;
    Ok(Response::json(&json!({ "auto": payload.auto })))
}

/// POST /updates/apply
fn updates_apply_handler(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({
        "ok": true,
        "output": "Already up to date."
    })))
}

/// GET or POST /updates/:name
fn updates_repo_handler(req: Request) -> Result<Response, ApiError> {
    let name = req
        .path_params
        .get("name")
        .cloned()
        .unwrap_or_else(|| "core".to_string());

    Ok(Response::json(&json!({
        "name": name,
        "up_to_date": true,
        "behind": 0,
        "ahead": 0
    })))
}

/// GET /mcp
fn mcp_show_handler(_req: Request) -> Result<Response, ApiError> {
    let tools = json!([
        {
            "name": "dsystem.list_items",
            "title": "List Items",
            "description": "List of widgets & plugins installed in this workspace, with their removable status.",
            "group": "dsystem",
            "enabled": true,
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dsystem.rebuild_status",
            "title": "Rebuild Status",
            "description": "Frontend asset rebuild status after a widget/plugin install/uninstall.",
            "group": "dsystem",
            "enabled": true,
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dsystem.uninstall",
            "title": "Uninstall",
            "description": "DESTRUKTIF — copot widget/plugin.",
            "group": "dsystem",
            "enabled": true,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "type": { "type": "string", "enum": ["widget", "plugin"] },
                    "slug": { "type": "string" },
                    "purge": { "type": "boolean" },
                    "confirm": { "type": "boolean" }
                },
                "required": ["type", "slug", "confirm"]
            }
        }
    ]);

    let mcp_url = "http://127.0.0.1:8000/mcp/dlabs";
    let claude_snippet = format!("claude mcp add dlabs {mcp_url}");
    let cursor_config = json!({
        "mcpServers": {
            "dlabs": {
                "url": mcp_url
            }
        }
    });

    Ok(Response::json(&json!({
        "globalEnabled": true,
        "tools": tools,
        "clients": {
            "serverUrl": mcp_url,
            "hasToken": false,
            "token": "",
            "snippets": {
                "claudeCode": claude_snippet,
                "cursorJson": serde_json::to_string_pretty(&cursor_config).unwrap_or_default()
            }
        }
    })))
}

/// PUT /mcp
fn mcp_update_handler(req: Request) -> Result<Response, ApiError> {
    mcp_show_handler(req)
}

pub fn package() -> Package {
    let mut router = Router::new();

    router.get("/items", items_handler);
    router.get("/rebuild/status", rebuild_status_handler);
    router.get("/updates", updates_handler);
    router.put("/updates/settings", updates_settings_handler);
    router.post("/updates/apply", updates_apply_handler);
    router.get("/updates/:name", updates_repo_handler);
    router.post("/updates/:name/check", updates_repo_handler);
    router.get("/mcp", mcp_show_handler);
    router.put("/mcp", mcp_update_handler);

    Package::new()
        .router(router)
        .mcp_tool(
            "dsystem.list_items",
            "List of widgets & plugins installed in this workspace, with their removable status.",
            |_args| serde_json::to_string(&get_inventory()).map_err(|e| e.to_string()),
        )
        .mcp_tool(
            "dsystem.rebuild_status",
            "Frontend asset rebuild status after a widget/plugin install/uninstall.",
            |_args| Ok(r#"{"state":"idle"}"#.to_string()),
        )
        .mcp_tool_with_schema(
            "dsystem.uninstall",
            "DESTRUKTIF — copot widget/plugin.",
            r#"{"type":"object","properties":{"type":{"type":"string"},"slug":{"type":"string"},"confirm":{"type":"boolean"}},"required":["type","slug","confirm"]}"#,
            |args_str| {
                let v: Value = serde_json::from_str(args_str).unwrap_or_default();
                let slug = v.get("slug").and_then(Value::as_str).unwrap_or("");
                let confirm = v.get("confirm").and_then(Value::as_bool).unwrap_or(false);
                if !confirm {
                    return Err("Confirm required".to_string());
                }
                if slug == "dsystem" {
                    return Err("Cannot uninstall dsystem".to_string());
                }
                Ok(format!(r#"{{"ok":true,"slug":"{slug}"}}"#))
            },
        )
}

export_package!(package);
