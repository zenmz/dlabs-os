//! Tool permission verification policies and callbacks.

use async_trait::async_trait;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

/// Decision outcome for an attempted tool execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolDecision {
    /// Allow the tool execution.
    Allow,
    /// Deny tool execution with the provided user-visible reason.
    Deny { reason: String },
}

impl ToolDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow)
    }

    pub fn deny(reason: impl Into<String>) -> Self {
        Self::Deny {
            reason: reason.into(),
        }
    }
}

/// Trait implemented by policies checking tool execution permissions.
#[async_trait]
pub trait PermissionChecker: Send + Sync {
    async fn check_tool_permission(&self, tool_name: &str, input: &Value) -> ToolDecision;
}

/// Always allows all requested tools without restrictions.
#[derive(Debug, Default, Clone, Copy)]
pub struct AllowAllPermissionChecker;

#[async_trait]
impl PermissionChecker for AllowAllPermissionChecker {
    async fn check_tool_permission(&self, _tool_name: &str, _input: &Value) -> ToolDecision {
        ToolDecision::Allow
    }
}

/// Permission checker using an asynchronous closure callback.
pub type AsyncPermissionFn = Arc<
    dyn Fn(&str, &Value) -> Pin<Box<dyn Future<Output = ToolDecision> + Send>> + Send + Sync,
>;

pub struct CallbackPermissionChecker {
    callback: AsyncPermissionFn,
}

impl std::fmt::Debug for CallbackPermissionChecker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallbackPermissionChecker").finish_non_exhaustive()
    }
}

impl CallbackPermissionChecker {
    pub fn new(callback: AsyncPermissionFn) -> Self {
        Self { callback }
    }
}

#[async_trait]
impl PermissionChecker for CallbackPermissionChecker {
    async fn check_tool_permission(&self, tool_name: &str, input: &Value) -> ToolDecision {
        (self.callback)(tool_name, input).await
    }
}

/// Write guard permission checker guarding against file mutations when peer data is present.
#[derive(Debug, Clone)]
pub struct WriteGuardPermissionChecker {
    client: reqwest::Client,
    peer_state_url: Option<String>,
}

impl WriteGuardPermissionChecker {
    pub const DENY_REASON: &'static str = "This chat contains data from other people, so it cannot write or edit files. Tell the owner; they can make the change in a new chat.";

    pub fn new(peer_state_url: Option<String>) -> Self {
        Self {
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(2))
                .build()
                .unwrap_or_default(),
            peer_state_url,
        }
    }

    fn is_write_tool(name: &str) -> bool {
        matches!(name, "Write" | "Edit" | "MultiEdit" | "NotebookEdit")
    }

    async fn tainted(&self, url: &str) -> Result<bool, reqwest::Error> {
        let json: Value = self
            .client
            .get(url)
            .header("Accept", "application/json")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(json.get("peer_data").is_some_and(|v| match v {
            Value::Bool(b) => *b,
            Value::Null => false,
            _ => true,
        }))
    }
}

impl WriteGuardPermissionChecker {
    /// Whether a write may run now; an unknown state counts as tainted, like the core's own rule.
    pub async fn writes_allowed(&self) -> bool {
        match &self.peer_state_url {
            Some(url) => !self.tainted(url).await.unwrap_or(true),
            None => true,
        }
    }
}

#[async_trait]
impl PermissionChecker for WriteGuardPermissionChecker {
    async fn check_tool_permission(&self, tool_name: &str, _input: &Value) -> ToolDecision {
        if !Self::is_write_tool(tool_name) || self.writes_allowed().await {
            ToolDecision::Allow
        } else {
            ToolDecision::deny(Self::DENY_REASON)
        }
    }
}
