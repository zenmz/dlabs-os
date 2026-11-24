use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use serde_json::Value;

use crate::protocol::{INVALID_PARAMS, JsonRpcError, ToolCallResult, ToolDefinition};
use crate::tool::{Tool, ToolContext, ToolError};

#[derive(Debug, Clone)]
pub struct McpToggleStore {
    inner: Arc<RwLock<ToggleState>>,
}

#[derive(Debug, Clone)]
struct ToggleState {
    global_enabled: bool,
    disabled: HashSet<String>,
}

impl Default for McpToggleStore {
    fn default() -> Self {
        Self::new()
    }
}

impl McpToggleStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(ToggleState {
                global_enabled: true,
                disabled: HashSet::new(),
            })),
        }
    }

    pub fn is_global_enabled(&self) -> bool {
        self.inner
            .read()
            .map(|g| g.global_enabled)
            .unwrap_or(true)
    }

    pub fn set_global_enabled(&self, enabled: bool) {
        if let Ok(mut g) = self.inner.write() {
            g.global_enabled = enabled;
        }
    }

    pub fn is_tool_enabled(&self, name: &str) -> bool {
        self.inner
            .read()
            .map(|g| g.global_enabled && !g.disabled.contains(name))
            .unwrap_or(true)
    }

    pub fn set_tool_enabled(&self, name: &str, enabled: bool) {
        if let Ok(mut g) = self.inner.write() {
            if enabled {
                g.disabled.remove(name);
            } else {
                g.disabled.insert(name.to_string());
            }
        }
    }

    pub fn disabled_tools(&self) -> Vec<String> {
        self.inner
            .read()
            .map(|g| g.disabled.iter().cloned().collect())
            .unwrap_or_default()
    }
}

pub type GuestToolCallback = Arc<
    dyn Fn(&ToolContext, &Value) -> Result<ToolCallResult, ToolError> + Send + Sync,
>;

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

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        (self.handler)(ctx, args)
    }
}

#[derive(Clone)]
pub struct ToolRegistry {
    tools: Arc<RwLock<HashMap<String, Arc<dyn Tool>>>>,
    package_tools: Arc<RwLock<HashMap<String, Vec<String>>>>,
    toggles: McpToggleStore,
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
            toggles: McpToggleStore::new(),
        }
    }

    pub fn toggles(&self) -> &McpToggleStore {
        &self.toggles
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
        let guest_tool = Arc::new(GuestTool {
            tool_name: name.to_string(),
            tool_description: description.to_string(),
            tool_schema: input_schema,
            read_only,
            allowed_with_peer_data,
            package_id: package_id.to_string(),
            handler,
        });

        if let Ok(mut g) = self.tools.write() {
            g.insert(name.to_string(), guest_tool);
        }

        if let Ok(mut g) = self.package_tools.write() {
            g.entry(package_id.to_string())
                .or_default()
                .push(name.to_string());
        }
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

    pub fn clear_all_guest_tools(&self) {
        let mut all_guest_names = Vec::new();
        if let Ok(mut pkg_map) = self.package_tools.write() {
            for names in pkg_map.values() {
                all_guest_names.extend(names.clone());
            }
            pkg_map.clear();
        }

        if let Ok(mut tools_map) = self.tools.write() {
            for name in all_guest_names {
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

    pub fn offered_tools(&self, tainted: bool) -> Vec<ToolDefinition> {
        if !self.toggles.is_global_enabled() {
            return Vec::new();
        }

        let tools = match self.tools.read() {
            Ok(g) => g,
            Err(_) => return Vec::new(),
        };

        let mut defs = Vec::new();
        for (name, tool) in tools.iter() {
            if !self.toggles.is_tool_enabled(name) {
                continue;
            }

            if tainted && !tool.is_read_only() && !tool.is_allowed_with_peer_data() {
                continue;
            }

            defs.push(tool.definition());
        }

        defs.sort_by(|a, b| a.name.cmp(&b.name));
        defs
    }

    pub async fn call_tool(
        &self,
        name: &str,
        ctx: &ToolContext,
        args: &Value,
    ) -> Result<ToolCallResult, JsonRpcError> {
        if !self.toggles.is_global_enabled() {
            return Err(JsonRpcError {
                code: INVALID_PARAMS,
                message: format!("Tool [{name}] not found."),
                data: None,
            });
        }

        let tool = match self.get_tool(name) {
            Some(t) => t,
            None => {
                return Err(JsonRpcError {
                    code: INVALID_PARAMS,
                    message: format!("Tool [{name}] not found."),
                    data: None,
                });
            }
        };

        if !self.toggles.is_tool_enabled(name) {
            return Err(JsonRpcError {
                code: INVALID_PARAMS,
                message: format!("Tool [{name}] not found."),
                data: None,
            });
        }

        if ctx.is_tainted() && !tool.is_read_only() && !tool.is_allowed_with_peer_data() {
            return Ok(ToolCallResult::error(
                "This chat already contains data from other people, so it cannot change the desktop.",
            ));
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
