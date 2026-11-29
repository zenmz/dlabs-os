use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use serde_json::Value;
use thiserror::Error;

use crate::backend::CoreBackend;
use crate::protocol::{ToolCallResult, ToolDefinition};

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("Validation error: {0}")]
    Validation(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Execution failed: {0}")]
    Execution(String),
    #[error("Peer data guardrail violation: {0}")]
    PeerDataGuardrail(String),
}

/// Header the assistant runtime sends on an owner chat's `dlabs` server; the model cannot set it.
pub const SESSION_HEADER: &str = "X-AiChat-Session";

/// The assistant chat behind one MCP request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatScope {
    /// `X-AiChat-Session`; `None` for a client that is not an assistant chat (the owner's own MCP client).
    pub session: Option<String>,
    /// The chat already holds member-written data; also true for an unknown or contact (`p2p-*`) session and without a session.
    pub tainted: bool,
    /// The project the chat belongs to (`{provider, ref, label}`), bound by the widget; `None` for the overlay.
    pub scope: Option<Value>,
}

impl ChatScope {
    /// A caller that is not an assistant chat: keeps every tool, but sends toward peers still count as tainted.
    pub fn untracked() -> Self {
        Self { session: None, tainted: true, scope: None }
    }

    pub async fn resolve(session: Option<&str>, backend: &dyn CoreBackend) -> Self {
        let Some(session) = session.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::untracked();
        };
        let tainted = session.starts_with("p2p-") || backend.session_peer_data(session).await.unwrap_or(true);
        let scope = backend.session_scope(session).await;
        Self { session: Some(session.to_string()), tainted, scope }
    }
}

/// Per-request tool context: the core backend and the taint of the calling chat.
pub struct ToolContext {
    backend: Arc<dyn CoreBackend>,
    session: Option<String>,
    tainted: AtomicBool,
    /// The chat's project scope, for tools that must not be told which project they are in.
    scope: Option<Value>,
}

impl ToolContext {
    pub fn new(backend: Arc<dyn CoreBackend>, scope: ChatScope) -> Self {
        Self { backend, session: scope.session, tainted: AtomicBool::new(scope.tainted), scope: scope.scope }
    }

    pub fn backend(&self) -> &dyn CoreBackend {
        self.backend.as_ref()
    }

    /// The request comes from an assistant chat (it carries the session header).
    pub fn is_tracked(&self) -> bool {
        self.session.is_some()
    }

    /// The `X-AiChat-Session` of the calling chat.
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// The project this chat is bound to, as the widget stored it (`{provider, ref, label}`).
    pub fn scope(&self) -> Option<&Value> {
        self.scope.as_ref()
    }

    /// Sends toward peers need the owner: true for a marked chat and for any caller that is not an assistant chat.
    pub fn is_tainted(&self) -> bool {
        self.tainted.load(Ordering::Relaxed)
    }

    /// A tracked assistant chat that holds member data: only read-only and peer-aware tools are offered.
    pub fn tracked_taint(&self) -> bool {
        self.is_tracked() && self.is_tainted()
    }

    /// Marks the chat for good once a tool hands it member-written content.
    pub async fn mark_tainted(&self) {
        let Some(session) = self.session.as_deref() else { return };
        if !self.tainted.swap(true, Ordering::Relaxed) && !session.starts_with("p2p-") {
            self.backend.mark_session_peer_data(session).await;
        }
    }
}

/// Peer-provenance stamp on tasks and workflow contexts written from a chat that holds member data.
pub const PEER_DATA_KEY: &str = "p2p_peer_data";

/// Whether a task (by its `metadata`) or a workflow (by its `context`) came from peers or from a marked chat.
pub fn carries_peer_data(row: &Value) -> bool {
    if let Some(context) = row.get("context").and_then(Value::as_object) {
        return context.contains_key(PEER_DATA_KEY);
    }
    row.get("metadata").and_then(Value::as_object).is_some_and(|meta| {
        [PEER_DATA_KEY, "p2p_task_ref", "p2p_provenance", "p2p_shared_board"]
            .iter()
            .any(|key| meta.contains_key(*key))
    })
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn input_schema(&self) -> Value;
    fn is_read_only(&self) -> bool;
    fn is_allowed_with_peer_data(&self) -> bool;

    fn definition(&self) -> ToolDefinition {
        ToolDefinition {
            name: self.name().to_string(),
            description: self.description().to_string(),
            input_schema: self.input_schema(),
        }
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError>;
}
