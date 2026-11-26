use std::sync::Arc;

use crate::events::EventRegistry;
use crate::extensions::ExtensionRegistry;
use crate::http::{Request, Response, Router};
use crate::jobs::JobRegistry;
use crate::lifecycle::LifecycleHooks;
use crate::mcp::{McpRegistry, ToolDef, ToolResult};

/// The primary plugin application container.
#[derive(Debug, Default, Clone)]
pub struct Package {
    router: Router,
    mcp: McpRegistry,
    jobs: JobRegistry,
    events: EventRegistry,
    extensions: ExtensionRegistry,
    lifecycle: LifecycleHooks,
}

impl Package {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn router(mut self, router: Router) -> Self {
        self.router = router;
        self
    }

    pub fn mcp_tool<F>(
        mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.mcp.register(name, description, handler);
        self
    }

    pub fn mcp_tool_with_schema<F>(
        mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        schema: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.mcp
            .register_with_schema(name, description, schema, handler);
        self
    }

    /// Like `mcp_tool_with_schema`, with the peer-data annotations of the tool.
    pub fn mcp_tool_annotated<F>(
        mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        schema: impl Into<String>,
        annotations: crate::mcp::McpAnnotations,
        handler: F,
    ) -> Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.mcp.register_annotated(name, description, schema, annotations, handler);
        self
    }

    pub fn job<F>(mut self, name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.jobs.register(name, handler);
        self
    }

    pub fn event<F>(mut self, event_name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(&str) -> Result<(), String> + Send + Sync + 'static,
    {
        self.events.subscribe(event_name, handler);
        self
    }

    pub fn extension<F>(
        mut self,
        point: impl Into<String>,
        method: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.extensions.register(point, method, handler);
        self
    }

    pub fn on_install<F>(mut self, handler: F) -> Self
    where
        F: Fn() -> Result<(), String> + Send + Sync + 'static,
    {
        self.lifecycle.on_install = Some(Arc::new(handler));
        self
    }

    pub fn on_upgrade<F>(mut self, handler: F) -> Self
    where
        F: Fn(&str) -> Result<(), String> + Send + Sync + 'static,
    {
        self.lifecycle.on_upgrade = Some(Arc::new(handler));
        self
    }

    pub fn on_uninstall<F>(mut self, handler: F) -> Self
    where
        F: Fn() -> Result<(), String> + Send + Sync + 'static,
    {
        self.lifecycle.on_uninstall = Some(Arc::new(handler));
        self
    }

    pub fn on_boot<F>(mut self, handler: F) -> Self
    where
        F: Fn() -> Result<(), String> + Send + Sync + 'static,
    {
        self.lifecycle.on_boot = Some(Arc::new(handler));
        self
    }

    pub fn get_router(&self) -> &Router {
        &self.router
    }

    pub fn client(&self) -> crate::testing::TestClient {
        crate::testing::TestClient::new(self.router.clone())
    }

    // ==========================================
    // DISPATCH METHODS
    // ==========================================

    pub fn dispatch(&self, req: Request) -> Response {
        self.router.dispatch(req)
    }

    pub fn list_mcp_tools(&self) -> Vec<ToolDef> {
        self.mcp.list()
    }

    pub fn call_mcp_tool(&self, name: &str, args_json: &str) -> ToolResult {
        self.mcp.call(name, args_json)
    }

    pub fn run_job(&self, name: &str, payload_json: &str) -> Result<String, String> {
        self.jobs.run(name, payload_json)
    }

    pub fn on_event(&self, name: &str, payload_json: &str) -> Result<(), String> {
        self.events.handle(name, payload_json)
    }

    pub fn call_extension(
        &self,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String> {
        self.extensions.call(point, method, input_json)
    }

    pub fn lifecycle_install(&self) -> Result<(), String> {
        self.lifecycle.install()
    }

    pub fn lifecycle_upgrade(&self, from_version: &str) -> Result<(), String> {
        self.lifecycle.upgrade(from_version)
    }

    pub fn lifecycle_uninstall(&self) -> Result<(), String> {
        self.lifecycle.uninstall()
    }

    pub fn lifecycle_boot(&self) -> Result<(), String> {
        self.lifecycle.boot()
    }
}
