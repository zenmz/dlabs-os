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
    pub fn new(peer_state_url: Option<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            peer_state_url,
        }
    }

    fn is_write_tool(name: &str) -> bool {
        let lowered = name.to_ascii_lowercase();
        lowered.contains("write")
            || lowered.contains("edit")
            || lowered.contains("bash")
            || lowered.contains("terminal")
    }
}

#[async_trait]
impl PermissionChecker for WriteGuardPermissionChecker {
    async fn check_tool_permission(&self, tool_name: &str, _input: &Value) -> ToolDecision {
        if !Self::is_write_tool(tool_name) {
            return ToolDecision::Allow;
        }

        let Some(ref url) = self.peer_state_url else {
            return ToolDecision::Allow;
        };

        // Query peer state endpoint
        match self.client.get(url).send().await {
            Ok(resp) => {
                if let Ok(json) = resp.json::<serde_json::Value>().await
                    && json.get("peer_data").and_then(|v| v.as_bool()).unwrap_or(false) {
                        return ToolDecision::deny(
                            "This chat contains data from other people, so it cannot write or edit files.",
                        );
                    }
                ToolDecision::Allow
            }
            Err(_) => {
                // Unknown state treated as tainted for security
                ToolDecision::deny("Failed to verify peer data status; write denied for safety.")
            }
        }
    }
}
