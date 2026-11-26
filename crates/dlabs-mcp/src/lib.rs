#![allow(clippy::collapsible_if, clippy::too_many_arguments)]

pub mod auth;
pub mod backend;
pub mod protocol;
pub mod registry;
pub mod routes;
pub mod server;
pub mod tool;
pub mod tools;

pub use auth::{verify_mcp_token_middleware, AuthConfig};
pub use backend::{
    ActivityFilter, Advanced, BackendResult, CoreBackend, Delegation, InstalledPackages, NewArtifact,
    NewTask, NewWorkflow, TaskChanges, TaskPage, TaskQuery, WorkflowKey, WorkflowPage, P2P_UNAVAILABLE,
};
pub use protocol::{
    ClientInfo, ContentItem, Implementation, InitializeParams, InitializeResult, JsonRpcError,
    JsonRpcRequest, JsonRpcResponse, ToolCallResult, ToolDefinition, ToolsListResult,
    DEFAULT_PROTOCOL_VERSION, INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND,
    PARSE_ERROR,
};
pub use registry::{
    CatalogEntry, GuestTool, GuestToolCallback, GuestToolFuture, McpToggles, ToolRegistry, GUEST_META_KEY,
    TOGGLES_SETTING,
};
pub use routes::{handle_mcp_endpoint, router, AppState};
pub use server::{
    McpServer, DEFAULT_INSTRUCTIONS, DEFAULT_SERVER_NAME, DEFAULT_SERVER_VERSION,
};
pub use tool::{
    carries_peer_data, ChatScope, Tool, ToolContext, ToolError, PEER_DATA_KEY, SESSION_HEADER,
};
pub use tools::{register_all_core_tools, register_metrics_tools, METRICS_PACKAGE};
