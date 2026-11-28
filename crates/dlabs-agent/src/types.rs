//! Domain models, configuration, and event primitives for the agent runtime.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Role of a message participant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    System,
}

/// A content block within a conversation message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ContentBlock {
    Text {
        text: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        #[serde(default)]
        is_error: bool,
    },
}

/// A complete message in conversation history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub content: Vec<ContentBlock>,
}

impl Message {
    pub fn user_text(text: impl Into<String>) -> Self {
        Self {
            role: Role::User,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }

    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self {
            role: Role::Assistant,
            content: vec![ContentBlock::Text { text: text.into() }],
        }
    }
}

/// Tool definition exposed to the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

/// Streaming event emitted by an agent during turn execution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// Incremental chunk of textual response.
    TextDelta {
        delta: String,
    },
    /// Model invoked a tool.
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    /// Result received or computed for a tool invocation.
    ToolResult {
        id: String,
        output: String,
        is_error: bool,
    },
    /// Cumulative token usage reported for the turn.
    Usage {
        input_tokens: u64,
        output_tokens: u64,
    },
    /// Estimated cost of the turn in USD.
    Cost {
        cost_usd: f64,
    },
    /// Error encountered during turn execution.
    Error {
        message: String,
    },
    /// Turn finished.
    Done {
        stop_reason: Option<String>,
        cancelled: bool,
    },
    /// The orchestrator's lead handed a round of tasks to its workers.
    Delegate {
        round: u32,
        tasks: Vec<DelegateTask>,
    },
    /// Text produced by a worker inside one delegated task.
    TaskText {
        task: String,
        delta: String,
    },
    /// A delegated task finished; `ok` is false when the worker failed.
    TaskDone {
        task: String,
        ok: bool,
        session: Option<String>,
    },
}

/// One task of an orchestrator round, as the lead wrote it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegateTask {
    pub id: String,
    pub worker: String,
    pub label: String,
    pub task: String,
}

/// Configuration for an external MCP server connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerConfig {
    #[serde(default = "default_server_type")]
    pub server_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
}

fn default_server_type() -> String {
    "http".to_string()
}

/// Configuration parameters for an agent session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionConfig {
    pub session_id: String,
    #[serde(default)]
    pub started: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_servers: Option<HashMap<String, McpServerConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_budget_usd: Option<f64>,
    #[serde(default)]
    pub isolated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peer_state_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            session_id: uuid::Uuid::new_v4().to_string(),
            started: false,
            model: None,
            effort: None,
            system_prompt: None,
            cwd: None,
            mcp_servers: None,
            tools: None,
            max_budget_usd: None,
            isolated: false,
            peer_state_url: None,
            api_key: None,
        }
    }
}

/// Token usage metadata for completed turns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

/// Summary result of a completed chat turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnResult {
    pub reply: String,
    pub cost_usd: f64,
    pub usage: TokenUsage,
    pub cancelled: bool,
}

/// Model descriptor advertised by agent runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub desc: String,
    #[serde(default)]
    pub efforts: Vec<String>,
}
