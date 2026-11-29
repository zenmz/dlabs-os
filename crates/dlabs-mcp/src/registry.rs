use std::collections::{BTreeSet, HashMap};
use std::pin::Pin;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::protocol::{INVALID_PARAMS, JsonRpcError, ToolCallResult, ToolDefinition};
use crate::tool::{Tool, ToolContext, ToolError};

/// Core setting holding the global and per-tool MCP switches: `{enabled: bool, disabled: [tool names]}`.
pub const TOGGLES_SETTING: &str = "mcp_tool_toggles";

/// The MCP switches as stored; read fresh for every request, so a change applies without a restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpToggles {
    pub enabled: bool,
    pub disabled: BTreeSet<String>,
}

impl Default for McpToggles {
    fn default() -> Self {
        Self { enabled: true, disabled: BTreeSet::new() }
    }
}

impl McpToggles {
    pub fn from_setting(stored: Option<&Value>) -> Self {
        let Some(stored) = stored else { return Self::default() };
        Self {
            enabled: stored.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            disabled: stored
                .get("disabled")
                .and_then(Value::as_array)
                .map(|names| names.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default(),
        }
    }

    pub fn to_setting(&self) -> Value {
        json!({ "enabled": self.enabled, "disabled": self.disabled })
    }

    pub fn is_tool_enabled(&self, name: &str) -> bool {
        !self.disabled.contains(name)
    }

    /// Offered and callable: the server is on and the tool is not switched off.
    pub fn allows(&self, name: &str) -> bool {
        self.enabled && self.is_tool_enabled(name)
    }

    pub fn set_tool_enabled(&mut self, name: &str, enabled: bool) {
        if enabled {
            self.disabled.remove(name);
        } else {
            self.disabled.insert(name.to_string());
        }
    }
}

pub type GuestToolFuture = Pin<Box<dyn Future<Output = Result<ToolCallResult, ToolError>> + Send>>;

/// Runs one call of a package tool with its JSON arguments.
pub type GuestToolCallback = Arc<dyn Fn(Value) -> GuestToolFuture + Send + Sync>;

/// Argument key the core sets on every package tool call; the caller's own value is replaced, so it cannot be spoofed.
pub const GUEST_META_KEY: &str = "_meta";

/// Result key a package may return to say "this reply carries member data": the core then marks the calling chat as
/// tainted, and the key is removed before the model sees the result. Only the core can untaint.
pub const GUEST_TAINT_KEY: &str = "__taint";

/// A tool exported by a package backend (its WASM `mcp` interface).
pub struct GuestTool {
    pub tool_name: String,
    pub tool_description: String,
    pub tool_schema: Value,
    pub read_only: bool,
    pub allowed_with_peer_data: bool,
    pub package_id: String,
    pub handler: GuestToolCallback,
}

impl std::fmt::Debug for GuestTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuestTool")
            .field("name", &self.tool_name)
            .field("description", &self.tool_description)
            .field("package_id", &self.package_id)
            .field("read_only", &self.read_only)
            .field("allowed_with_peer_data", &self.allowed_with_peer_data)
            .finish()
    }
}

#[async_trait]
impl Tool for GuestTool {
    fn name(&self) -> &str {
        &self.tool_name
    }

    fn description(&self) -> &str {
        &self.tool_description
    }

    fn input_schema(&self) -> Value {
        self.tool_schema.clone()
    }

    fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        self.allowed_with_peer_data
    }

    /// Packages see the calling chat in `_meta`: `{"dlabs/chat_session": id|null, "dlabs/chat_tainted": bool}`.
    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let mut args = match args {
            Value::Object(map) => map.clone(),
            _ => serde_json::Map::new(),
        };
        // A caller's own `_meta` or `__taint` in the arguments is dropped, so neither can be spoofed.
        args.remove(GUEST_TAINT_KEY);
        args.insert(
            GUEST_META_KEY.to_string(),
            json!({
                "dlabs/chat_session": ctx.session(),
                "dlabs/chat_tainted": ctx.is_tainted(),
                "dlabs/chat_scope": ctx.scope(),
            }),
        );
        let result = (self.handler)(Value::Object(args)).await?;
        Ok(apply_guest_taint(ctx, result).await)
    }
}

/// One registered tool with the group it belongs to: `core`, or the owning package id.
#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub definition: ToolDefinition,
    pub group: String,
}

#[derive(Clone)]
pub struct ToolRegistry {
    tools: Arc<RwLock<HashMap<String, Arc<dyn Tool>>>>,
    package_tools: Arc<RwLock<HashMap<String, Vec<String>>>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: Arc::new(RwLock::new(HashMap::new())),
            package_tools: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn register(&self, tool: Arc<dyn Tool>) {
        if let Ok(mut g) = self.tools.write() {
            g.insert(tool.name().to_string(), tool);
        }
    }

    pub fn register_guest_tool(
        &self,
        package_id: &str,
        name: &str,
        description: &str,
        input_schema: Value,
        read_only: bool,
        allowed_with_peer_data: bool,
        handler: GuestToolCallback,
    ) {
        self.register_package_tool(
            package_id,
            Arc::new(GuestTool {
                tool_name: name.to_string(),
                tool_description: description.to_string(),
                tool_schema: input_schema,
                read_only,
                allowed_with_peer_data,
                package_id: package_id.to_string(),
                handler,
            }),
        );
    }

    /// Registers a tool owned by a package, so `unregister_package_tools` removes it with the package.
    pub fn register_package_tool(&self, package_id: &str, tool: Arc<dyn Tool>) {
        let name = tool.name().to_string();
        if let Ok(mut g) = self.tools.write() {
            g.insert(name.clone(), tool);
        }

        if let Ok(mut g) = self.package_tools.write() {
            g.entry(package_id.to_string()).or_default().push(name);
        }
    }

    /// Replaces the whole tool set of a package; an empty set still records the package as registered.
    pub fn replace_package_tools(&self, package_id: &str, tools: Vec<Arc<dyn Tool>>) {
        self.unregister_package_tools(package_id);
        let names = tools.iter().map(|t| t.name().to_string()).collect();
        if let Ok(mut g) = self.tools.write() {
            for tool in tools {
                g.insert(tool.name().to_string(), tool);
            }
        }
        if let Ok(mut g) = self.package_tools.write() {
            g.insert(package_id.to_string(), names);
        }
    }

    pub fn has_package(&self, package_id: &str) -> bool {
        self.package_tools
            .read()
            .is_ok_and(|g| g.contains_key(package_id))
    }

    pub fn unregister_package_tools(&self, package_id: &str) {
        let mut tool_names = Vec::new();
        if let Ok(mut pkg_map) = self.package_tools.write() {
            if let Some(names) = pkg_map.remove(package_id) {
                tool_names = names;
            }
        }

        if let Ok(mut tools_map) = self.tools.write() {
            for name in tool_names {
                tools_map.remove(&name);
            }
        }
    }

    pub fn get_tool(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.read().ok().and_then(|g| g.get(name).cloned())
    }

    pub fn tool_names(&self) -> Vec<String> {
        self.tools
            .read()
            .map(|g| g.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// Every registered tool regardless of toggles, sorted by group then name.
    pub fn catalog(&self) -> Vec<CatalogEntry> {
        let owners: HashMap<String, String> = self
            .package_tools
            .read()
            .map(|g| {
                g.iter()
                    .flat_map(|(package, names)| names.iter().map(move |n| (n.clone(), package.clone())))
                    .collect()
            })
            .unwrap_or_default();
        let mut entries: Vec<CatalogEntry> = self
            .tools
            .read()
            .map(|g| {
                g.iter()
                    .map(|(name, tool)| CatalogEntry {
                        definition: tool.definition(),
                        group: owners.get(name).cloned().unwrap_or_else(|| "core".to_string()),
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| (&a.group, &a.definition.name).cmp(&(&b.group, &b.definition.name)));
        entries
    }

    /// Tools this request may see: toggles, and in a tracked chat holding member data only read-only and peer-aware tools.
    pub fn offered_tools(&self, toggles: &McpToggles, tracked_taint: bool) -> Vec<ToolDefinition> {
        let Ok(tools) = self.tools.read() else {
            return Vec::new();
        };
        let mut defs: Vec<ToolDefinition> = tools
            .iter()
            .filter(|(name, tool)| {
                toggles.allows(name)
                    && (!tracked_taint || tool.is_read_only() || tool.is_allowed_with_peer_data())
            })
            .map(|(_, tool)| tool.definition())
            .collect();
        defs.sort_by(|a, b| a.name.cmp(&b.name));
        defs
    }

    pub async fn call_tool(
        &self,
        name: &str,
        ctx: &ToolContext,
        args: &Value,
        toggles: &McpToggles,
    ) -> Result<ToolCallResult, JsonRpcError> {
        let not_found = || JsonRpcError {
            code: INVALID_PARAMS,
            message: format!("Tool [{name}] not found."),
            data: None,
        };
        let Some(tool) = self.get_tool(name) else {
            return Err(not_found());
        };
        if !toggles.allows(name)
            || (ctx.tracked_taint() && !tool.is_read_only() && !tool.is_allowed_with_peer_data())
        {
            return Err(not_found());
        }

        match tool.execute(ctx, args).await {
            Ok(result) => Ok(result),
            Err(ToolError::Validation(msg))
            | Err(ToolError::Execution(msg))
            | Err(ToolError::NotFound(msg))
            | Err(ToolError::PeerDataGuardrail(msg)) => Ok(ToolCallResult::error(msg)),
        }
    }
}

/// Honours a package's `__taint` claim on its own result: the chat is marked before the model reads the text, and the
/// marker itself never reaches it.
async fn apply_guest_taint(ctx: &ToolContext, result: ToolCallResult) -> ToolCallResult {
    let mut content = result.content.clone();
    let mut claimed = false;
    for item in content.iter_mut() {
        let Ok(mut value) = serde_json::from_str::<Value>(&item.text) else { continue };
        let Some(flag) = value.as_object_mut().and_then(|obj| obj.remove(GUEST_TAINT_KEY)) else { continue };
        if flag.as_bool().unwrap_or(false) {
            claimed = true;
        }
        item.text = value.to_string();
    }
    if claimed {
        ctx.mark_tainted().await;
    }
    ToolCallResult { content, is_error: result.is_error }
}
