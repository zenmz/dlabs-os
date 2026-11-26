use std::fmt;
use std::sync::Arc;

pub use crate::bindings::exports::dlabsos::plugin::mcp::{ToolDef, ToolResult};

pub type McpHandlerFn = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// How a tool behaves toward a chat that already holds member-written data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct McpAnnotations {
    /// Changes nothing; always offered.
    pub read_only: bool,
    /// Changes state but applies the peer-data rules itself; still offered to a marked chat.
    pub allowed_with_peer_data: bool,
}

pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: String,
    pub read_only: bool,
    pub allowed_with_peer_data: bool,
    pub handler: McpHandlerFn,
}

impl fmt::Debug for McpTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpTool")
            .field("name", &self.name)
            .field("description", &self.description)
            .field("read_only", &self.read_only)
            .field("allowed_with_peer_data", &self.allowed_with_peer_data)
            .finish_non_exhaustive()
    }
}

#[derive(Default, Clone)]
pub struct McpRegistry {
    tools: Vec<Arc<McpTool>>,
}

impl fmt::Debug for McpRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpRegistry")
            .field("tools_count", &self.tools.len())
            .finish()
    }
}

impl McpRegistry {
    pub fn new() -> Self {
        Self { tools: Vec::new() }
    }

    pub fn register<F>(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        handler: F,
    ) -> &mut Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.register_with_schema(name, description, "{\"type\":\"object\"}", handler)
    }

    pub fn register_with_schema<F>(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: impl Into<String>,
        handler: F,
    ) -> &mut Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.register_annotated(name, description, input_schema, McpAnnotations::default(), handler)
    }

    /// Registers a tool with its peer-data annotations, which decide whether a chat holding member data is offered it.
    pub fn register_annotated<F>(
        &mut self,
        name: impl Into<String>,
        description: impl Into<String>,
        input_schema: impl Into<String>,
        annotations: McpAnnotations,
        handler: F,
    ) -> &mut Self
    where
        F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
    {
        self.tools.push(Arc::new(McpTool {
            name: name.into(),
            description: description.into(),
            input_schema: input_schema.into(),
            read_only: annotations.read_only,
            allowed_with_peer_data: annotations.allowed_with_peer_data,
            handler: Arc::new(handler),
        }));
        self
    }

    pub fn list(&self) -> Vec<ToolDef> {
        self.tools
            .iter()
            .map(|t| ToolDef {
                name: t.name.clone(),
                description: t.description.clone(),
                input_schema: t.input_schema.clone(),
                read_only: t.read_only,
                allowed_with_peer_data: t.allowed_with_peer_data,
            })
            .collect()
    }

    pub fn call(&self, name: &str, args_json: &str) -> ToolResult {
        if let Some(tool) = self.tools.iter().find(|t| t.name == name) {
            match (tool.handler)(args_json) {
                Ok(content) => ToolResult {
                    content,
                    is_error: false,
                },
                Err(err) => ToolResult {
                    content: err,
                    is_error: true,
                },
            }
        } else {
            ToolResult {
                content: format!("Tool '{name}' not found"),
                is_error: true,
            }
        }
    }
}
