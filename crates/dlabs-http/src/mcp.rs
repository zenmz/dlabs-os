//! The `dlabs` MCP server at `/mcp/dlabs`: core tools over the real core state, metrics tools, and package guest tools.

pub mod backend;

pub use backend::CoreMcpBackend;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use dlabs_mcp::{AuthConfig, GuestTool, McpServer, McpToggles, Tool, ToolCallResult, ToolError, ToolRegistry, TOGGLES_SETTING};
use dlabs_plugin_host::PluginHostManager;
use dlabs_plugin_host::manager::GuestMcpTool;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::message::ValidationErrorResponse;
use crate::router::AppState;

/// The server plus the package backends whose tools it currently carries.
struct DlabsMcp {
    server: Arc<McpServer>,
    manager: Option<Arc<PluginHostManager>>,
    synced: Mutex<HashSet<String>>,
}

impl DlabsMcp {
    fn new(state: &AppState) -> Arc<Self> {
        let registry = Arc::new(ToolRegistry::new());
        dlabs_mcp::register_all_core_tools(&registry);
        registry.register(Arc::new(dlabs_mcp::tools::GetDesktopContextTool));
        dlabs_mcp::register_metrics_tools(&registry, &format!("http://127.0.0.1:{}", state.config.ports.metrics));
        let backend = Arc::new(CoreMcpBackend::new(state.clone()));
        let mcp = Arc::new(Self {
            server: Arc::new(McpServer::new(registry, backend)),
            manager: state.plugin_manager.clone(),
            synced: Mutex::new(HashSet::new()),
        });
        if let Some(bus) = state.event_bus.clone()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let server = Arc::clone(&mcp.server);
            runtime.spawn(async move {
                let mut events = bus.subscribe::<dlabs_events::PluginChanged>().await;
                loop {
                    match events.recv().await {
                        Ok(event) => server.handle_plugin_changed(&event),
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
        }
        mcp
    }

    fn server(&self) -> &Arc<McpServer> {
        &self.server
    }

    /// Mirrors the loaded package backends: drops tools of unloaded ones, lists tools of new or invalidated ones.
    async fn sync_guest_tools(&self) {
        let Some(manager) = &self.manager else { return };
        let registry = self.server.registry();
        let loaded: HashSet<String> = manager.loaded_packages().await.iter().map(|p| p.slug.clone()).collect();
        let mut synced = self.synced.lock().await;

        synced.retain(|slug| {
            let keep = loaded.contains(slug);
            if !keep {
                registry.unregister_package_tools(slug);
            }
            keep
        });

        for slug in &loaded {
            if synced.contains(slug) && registry.has_package(slug) {
                continue;
            }
            let tools = match manager.list_mcp_tools(slug).await {
                Ok(tools) => tools.into_iter().map(|t| guest_tool(manager, slug, t)).collect(),
                Err(error) => {
                    tracing::debug!(slug, %error, "package exports no MCP tools");
                    Vec::new()
                }
            };
            registry.replace_package_tools(slug, tools);
            synced.insert(slug.clone());
        }
    }
}

fn guest_tool(manager: &Arc<PluginHostManager>, slug: &str, def: GuestMcpTool) -> Arc<dyn Tool> {
    let schema = serde_json::from_str::<Value>(&def.input_schema)
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
    let manager = Arc::clone(manager);
    let (package, name) = (slug.to_string(), def.name.clone());
    Arc::new(GuestTool {
        tool_name: def.name,
        tool_description: def.description,
        tool_schema: schema,
        read_only: def.read_only,
        allowed_with_peer_data: def.allowed_with_peer_data,
        package_id: slug.to_string(),
        handler: Arc::new(move |args: Value| {
            let (manager, package, name) = (Arc::clone(&manager), package.clone(), name.clone());
            Box::pin(async move {
                let (content, is_error) = manager
                    .call_mcp_tool(&package, &name, &args.to_string())
                    .await
                    .map_err(ToolError::Execution)?;
                Ok(if is_error { ToolCallResult::error(content) } else { ToolCallResult::text(content) })
            })
        }),
    })
}

/// `POST /mcp/dlabs` (bearer `secrets.mcp_token`, loopback peers only) and the DSystem MCP panel API on one registry.
pub fn routes(state: &AppState) -> Router<AppState> {
    let mcp = DlabsMcp::new(state);
    let auth = AuthConfig::new(state.config.secrets.mcp_token.clone());
    let synced = Arc::clone(&mcp);
    let endpoint = dlabs_mcp::router(Arc::clone(mcp.server()), auth).layer(middleware::from_fn(move |req: Request, next: Next| {
        let mcp = Arc::clone(&synced);
        async move {
            mcp.sync_guest_tools().await;
            next.run(req).await
        }
    }));
    let (show, update) = (Arc::clone(&mcp), mcp);
    Router::new().route_service("/mcp/dlabs", endpoint).route(
        "/api/plugins/dsystem/mcp",
        get(move |State(state): State<AppState>| async move { panel(&show, &state).await })
            .put(move |State(state): State<AppState>, Json(body): Json<Value>| async move { update_panel(&update, &state, &body).await }),
    )
}

/// `vendor.list_items` -> `List Items`.
fn headline(name: &str) -> String {
    let last = name.rsplit('.').next().unwrap_or(name);
    last.split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `GET /api/plugins/dsystem/mcp`: every registered tool with its switch, and ready-made client configs.
async fn panel(mcp: &DlabsMcp, state: &AppState) -> Response {
    mcp.sync_guest_tools().await;
    let toggles = mcp.server().toggles().await;
    let tools: Vec<Value> = mcp
        .server()
        .registry()
        .catalog()
        .into_iter()
        .map(|entry| {
            let name = entry.definition.name;
            json!({
                "name": name,
                "title": headline(&name),
                "description": entry.definition.description,
                "group": entry.group,
                "enabled": toggles.is_tool_enabled(&name),
                "inputSchema": entry.definition.input_schema,
            })
        })
        .collect();

    let mcp_url = format!("http://127.0.0.1:{}/mcp/dlabs", state.config.ports.core);
    let mcp_token = state.config.secrets.mcp_token.clone().unwrap_or_default();
    let (claude_snippet, agy_snippet, cursor_server) = if mcp_token.is_empty() {
        (
            format!("claude mcp add dlabs {mcp_url}"),
            format!("agy mcp add dlabs {mcp_url}"),
            json!({ "url": mcp_url }),
        )
    } else {
        let header = format!("Authorization: Bearer {mcp_token}");
        (
            format!("claude mcp add dlabs {mcp_url} --header \"{header}\""),
            // agy rejects flags placed after the server name
            format!("agy mcp add --header \"{header}\" dlabs {mcp_url}"),
            json!({ "url": mcp_url, "headers": { "Authorization": format!("Bearer {mcp_token}") } }),
        )
    };
    let cursor_config = json!({ "mcpServers": { "dlabs": cursor_server } });

    Json(json!({
        "globalEnabled": toggles.enabled,
        "tools": tools,
        "clients": {
            "serverUrl": mcp_url,
            "hasToken": !mcp_token.is_empty(),
            "token": mcp_token,
            "snippets": {
                "claudeCode": claude_snippet,
                "antigravity": agy_snippet,
                "cursorJson": serde_json::to_string_pretty(&cursor_config).unwrap_or_default(),
            }
        }
    }))
    .into_response()
}

/// A `boolean` field the way the upstream validator reads it: true/false, 1/0, "1"/"0".
fn boolean(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => match n.as_i64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        Value::String(s) if s == "1" => Some(true),
        Value::String(s) if s == "0" => Some(false),
        _ => None,
    }
}

/// `PUT /api/plugins/dsystem/mcp` with `globalEnabled`, or `tool` + `enabled`; persists `mcp_tool_toggles`.
async fn update_panel(mcp: &DlabsMcp, state: &AppState, body: &Value) -> Response {
    let mut errors: HashMap<String, Vec<String>> = HashMap::new();
    let field = |key: &str| body.get(key).filter(|v| !v.is_null());
    let global = field("globalEnabled").map(|v| boolean(v).ok_or(()));
    let tool = field("tool").map(|v| v.as_str().map(str::to_string).ok_or(()));
    let enabled = field("enabled").map(|v| boolean(v).ok_or(()));
    if matches!(global, Some(Err(()))) {
        errors.insert("globalEnabled".into(), vec!["The global enabled field must be true or false.".into()]);
    }
    if matches!(tool, Some(Err(()))) {
        errors.insert("tool".into(), vec!["The tool field must be a string.".into()]);
    }
    if matches!(enabled, Some(Err(()))) {
        errors.insert("enabled".into(), vec!["The enabled field must be true or false.".into()]);
    }
    if !errors.is_empty() {
        return ValidationErrorResponse::new("The given data was invalid.", errors).into_response();
    }

    let mut toggles: McpToggles = mcp.server().toggles().await;
    if let Some(Ok(on)) = global {
        toggles.enabled = on;
    }
    if let (Some(Ok(name)), Some(Ok(on))) = (tool, enabled) {
        toggles.set_tool_enabled(&name, on);
    }
    let Some(pool) = state.pool().await else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "Database unavailable" }))).into_response();
    };
    if let Err(error) = state.set_setting(&pool, TOGGLES_SETTING, &toggles.to_setting()).await {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": error.to_string() }))).into_response();
    }
    panel(mcp, state).await
}
