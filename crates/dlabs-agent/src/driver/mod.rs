//! Driver interfaces and implementations for agent execution backends.

pub mod anthropic_api;
pub mod claude_cli;
pub mod mock;

use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::types::{AgentEvent, Message, ModelInfo, SessionConfig, TurnResult};
use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Common execution driver interface for running conversational turns.
#[async_trait]
pub trait AgentDriver: Send + Sync {
    /// Executes a single chat turn given configuration, history, and the incoming prompt.
    async fn run_turn(
        &self,
        config: &SessionConfig,
        history: &[Message],
        prompt: &str,
        event_tx: mpsc::Sender<AgentEvent>,
        cancel: CancellationToken,
        permission_checker: Option<Arc<dyn PermissionChecker>>,
    ) -> Result<TurnResult, AgentError>;

    /// Lists or probes supported models reported by the driver.
    async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError>;
}
