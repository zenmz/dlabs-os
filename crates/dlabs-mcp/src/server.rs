use std::sync::Arc;

use serde_json::{json, Value};
use tracing::{debug, info};

use crate::protocol::{
    DEFAULT_PROTOCOL_VERSION, Implementation, InitializeResult, INVALID_PARAMS,
    JsonRpcRequest, JsonRpcResponse, METHOD_NOT_FOUND, ToolsListResult,
};
use crate::registry::ToolRegistry;
use crate::tool::ToolContext;

pub const DEFAULT_SERVER_NAME: &str = "DLabsOS";
pub const DEFAULT_SERVER_VERSION: &str = "1.0.0";
pub const DEFAULT_INSTRUCTIONS: &str = "Tools for the DLabsOS personal assistant: recalling old conversations, reading the desktop state,\nand operating installed plugin features (e.g. DWebEnv). Call a tool when the\nanswer depends on memory, desktop state, or an action on the user's server.";

#[derive(Clone)]
pub struct McpServer {
    name: String,
    version: String,
    instructions: String,
    registry: Arc<ToolRegistry>,
    context: ToolContext,
}

impl McpServer {
    pub fn new(registry: Arc<ToolRegistry>, context: ToolContext) -> Self {
        Self {
            name: DEFAULT_SERVER_NAME.to_string(),
            version: DEFAULT_SERVER_VERSION.to_string(),
            instructions: DEFAULT_INSTRUCTIONS.to_string(),
            registry,
            context,
        }
    }

    pub fn with_info(
        mut self,
        name: impl Into<String>,
        version: impl Into<String>,
        instructions: impl Into<String>,
    ) -> Self {
        self.name = name.into();
        self.version = version.into();
        self.instructions = instructions.into();
        self
    }

    pub fn registry(&self) -> &Arc<ToolRegistry> {
        &self.registry
    }

    pub fn context(&self) -> &ToolContext {
        &self.context
    }

    pub fn invalidate_sessions(&self) {
        info!("Invalidating MCP sessions and clearing guest tools on plugin change");
        self.registry.clear_all_guest_tools();
    }

    pub fn handle_plugin_changed(&self, event: &dlabs_events::PluginChanged) {
        info!(
            plugin_id = %event.plugin_id,
            action = %event.action,
            "Received PluginChanged event in MCP server"
        );
        self.registry.unregister_package_tools(&event.plugin_id);
    }

    pub async fn handle_request(&self, req: JsonRpcRequest) -> Option<JsonRpcResponse> {
        debug!(method = %req.method, "Handling MCP JSON-RPC request");

        match req.method.as_str() {
            "initialize" => {
                let requested_version = req
                    .params
                    .as_ref()
                    .and_then(|p| p.get("protocolVersion"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(DEFAULT_PROTOCOL_VERSION);

                let result = InitializeResult {
                    protocol_version: requested_version.to_string(),
                    capabilities: json!({
                        "tools": { "listChanged": false },
                        "resources": { "listChanged": false },
                        "prompts": { "listChanged": false },
                    }),
                    server_info: Implementation {
                        name: self.name.clone(),
                        version: self.version.clone(),
                    },
                    instructions: Some(self.instructions.clone()),
                };

                Some(JsonRpcResponse::success(
                    req.id,
                    serde_json::to_value(result).unwrap_or(Value::Null),
                ))
            }
            "notifications/initialized" => {
                debug!("Client completed MCP initialization handshake");
                None
            }
            "ping" => Some(JsonRpcResponse::success(req.id, json!({}))),
            "tools/list" => {
                let is_tainted = self.context.is_tainted();
                let tools = self.registry.offered_tools(is_tainted);
                let result = ToolsListResult {
                    tools,
                    next_cursor: None,
                };
                Some(JsonRpcResponse::success(
                    req.id,
                    serde_json::to_value(result).unwrap_or(Value::Null),
                ))
            }
            "tools/call" => {
                let params = match req.params.as_ref() {
                    Some(p) => p,
                    None => {
                        return Some(JsonRpcResponse::error(
                            req.id,
                            INVALID_PARAMS,
                            "Missing [name] parameter.",
                        ));
                    }
                };

                let name = match params.get("name").and_then(|v| v.as_str()) {
                    Some(n) => n,
                    None => {
                        return Some(JsonRpcResponse::error(
                            req.id,
                            INVALID_PARAMS,
                            "Missing [name] parameter.",
                        ));
                    }
                };

                let empty_args = json!({});
                let arguments = params.get("arguments").unwrap_or(&empty_args);

                match self.registry.call_tool(name, &self.context, arguments).await {
                    Ok(tool_res) => Some(JsonRpcResponse::success(
                        req.id,
                        serde_json::to_value(tool_res).unwrap_or(Value::Null),
                    )),
                    Err(rpc_err) => Some(JsonRpcResponse {
                        jsonrpc: "2.0".to_string(),
                        id: req.id,
                        result: None,
                        error: Some(rpc_err),
                    }),
                }
            }
            other => Some(JsonRpcResponse::error(
                req.id,
                METHOD_NOT_FOUND,
                format!("Method [{other}] not found."),
            )),
        }
    }
}
