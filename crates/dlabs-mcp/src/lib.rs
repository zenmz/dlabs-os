#![allow(clippy::collapsible_if, clippy::too_many_arguments)]

pub mod auth;
pub mod protocol;
pub mod registry;
pub mod routes;
pub mod server;
pub mod tool;
pub mod tools;

pub use auth::{verify_mcp_token_middleware, AuthConfig};
pub use protocol::{
    ClientInfo, ContentItem, Implementation, InitializeParams, InitializeResult, JsonRpcError,
    JsonRpcRequest, JsonRpcResponse, ToolCallResult, ToolDefinition, ToolsListResult,
    DEFAULT_PROTOCOL_VERSION, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND,
    PARSE_ERROR,
};
pub use registry::{GuestTool, GuestToolCallback, McpToggleStore, ToolRegistry};
pub use routes::{handle_mcp_endpoint, router, AppState};
pub use server::{
    McpServer, DEFAULT_INSTRUCTIONS, DEFAULT_SERVER_NAME, DEFAULT_SERVER_VERSION,
};
pub use tool::{
    ActivityRecord, TaskRecord, Tool, ToolContext, ToolError, WorkflowArtifact, WorkflowRecord,
};
pub use tools::register_all_core_tools;
