//! In-process agent runtime for DLabsOS.
//!
//! Provides conversation sessions, streaming events, tool permission checks,
//! and turn cancellation driving the headless Claude Code CLI with a direct
//! Anthropic Messages API fallback, plus the Antigravity and Codex CLI providers.

pub mod api;
pub mod driver;
pub mod error;
pub mod manager;
pub mod orchestrator;
pub mod permission;
pub mod provider;
pub mod tasks;
pub mod session;
pub mod turns;
pub mod types;

pub use api::{start_agent_server, AgentHandle, AgentServerConfig};
pub use driver::anthropic_api::AnthropicApiDriver;
pub use driver::claude_cli::ClaudeCliDriver;
pub use driver::mock::MockDriver;
pub use driver::AgentDriver;
pub use error::AgentError;
pub use manager::AgentManager;
pub use permission::{
    AllowAllPermissionChecker, CallbackPermissionChecker, PermissionChecker, ToolDecision,
    WriteGuardPermissionChecker,
};
pub use provider::{AgyDriver, CodexDriver, ProviderDriver, Providers, SessionSpec, TurnCode, TurnError};
pub use session::AgentSession;
pub use types::{
    AgentEvent, ContentBlock, McpServerConfig, Message, ModelInfo, Role, SessionConfig,
    TokenUsage, ToolDefinition, TurnResult,
};
