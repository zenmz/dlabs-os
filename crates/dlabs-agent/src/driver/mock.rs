//! Mock agent driver for deterministic unit and integration testing.

use super::AgentDriver;
use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::types::{AgentEvent, Message, ModelInfo, SessionConfig, TokenUsage, TurnResult};
use async_trait::async_trait;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Mock driver supporting configurable mock responses, token deltas, and tool calls.
#[derive(Debug, Clone)]
pub struct MockDriver {
    pub scripted_responses: Vec<String>,
    pub simulate_tool_call: Option<(String, serde_json::Value)>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
}

impl Default for MockDriver {
    fn default() -> Self {
        Self {
            scripted_responses: vec!["Hello from mock agent!".to_string()],
            simulate_tool_call: None,
            input_tokens: 10,
            output_tokens: 15,
            cost_usd: 0.001,
        }
    }
}

impl MockDriver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_response(response: impl Into<String>) -> Self {
        Self {
            scripted_responses: vec![response.into()],
            ..Default::default()
        }
    }

    pub fn with_tool_call(
        tool_name: impl Into<String>,
        input: serde_json::Value,
        response: impl Into<String>,
    ) -> Self {
        Self {
            scripted_responses: vec![response.into()],
            simulate_tool_call: Some((tool_name.into(), input)),
            ..Default::default()
        }
    }
}

#[async_trait]
impl AgentDriver for MockDriver {
    async fn run_turn(
        &self,
        _config: &SessionConfig,
        _history: &[Message],
        prompt: &str,
        event_tx: mpsc::Sender<AgentEvent>,
        cancel: CancellationToken,
        permission_checker: Option<Arc<dyn PermissionChecker>>,
    ) -> Result<TurnResult, AgentError> {
        if cancel.is_cancelled() {
            let _ = event_tx
                .send(AgentEvent::Done {
                    stop_reason: Some("cancelled".to_string()),
                    cancelled: true,
                })
                .await;
            return Err(AgentError::Cancelled);
        }

        // Simulate tool call if configured
        if let Some((ref tool_name, ref tool_input)) = self.simulate_tool_call {
            let tool_id = format!("call_{}", uuid::Uuid::new_v4().simple());

            if let Some(ref checker) = permission_checker {
                let decision = checker.check_tool_permission(tool_name, tool_input).await;
                if !decision.is_allowed() {
                    let reason = match decision {
                        crate::permission::ToolDecision::Deny { reason } => reason,
                        _ => "Denied".to_string(),
                    };
                    let _ = event_tx
                        .send(AgentEvent::Error {
                            message: format!("Tool {tool_name} denied: {reason}"),
                        })
                        .await;
                    return Err(AgentError::PermissionDenied(reason));
                }
            }

            let _ = event_tx
                .send(AgentEvent::ToolUse {
                    id: tool_id.clone(),
                    name: tool_name.clone(),
                    input: tool_input.clone(),
                })
                .await;

            let _ = event_tx
                .send(AgentEvent::ToolResult {
                    id: tool_id,
                    output: serde_json::json!({"status": "ok"}).to_string(),
                    is_error: false,
                })
                .await;
        }

        // Select scripted response or echo prompt
        let reply = self
            .scripted_responses
            .first()
            .cloned()
            .unwrap_or_else(|| format!("Echo: {prompt}"));

        // Emit text delta in chunks
        for word in reply.split_inclusive(' ') {
            if cancel.is_cancelled() {
                let _ = event_tx
                    .send(AgentEvent::Done {
                        stop_reason: Some("cancelled".to_string()),
                        cancelled: true,
                    })
                    .await;
                return Err(AgentError::Cancelled);
            }

            let _ = event_tx
                .send(AgentEvent::TextDelta {
                    delta: word.to_string(),
                })
                .await;
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }

        let usage = TokenUsage {
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
        };

        let _ = event_tx
            .send(AgentEvent::Usage {
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
            })
            .await;

        let _ = event_tx
            .send(AgentEvent::Cost {
                cost_usd: self.cost_usd,
            })
            .await;

        let _ = event_tx
            .send(AgentEvent::Done {
                stop_reason: Some("end_turn".to_string()),
                cancelled: false,
            })
            .await;

        Ok(TurnResult {
            reply,
            cost_usd: self.cost_usd,
            usage,
            cancelled: false,
        })
    }

    async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        Ok(vec![
            ModelInfo {
                id: "claude-3-7-sonnet-20250219".to_string(),
                name: "Claude 3.7 Sonnet".to_string(),
                desc: "Most capable model for coding and agentic workflows".to_string(),
                efforts: vec!["low".to_string(), "medium".to_string(), "high".to_string()],
            },
            ModelInfo {
                id: "claude-3-5-sonnet-20241022".to_string(),
                name: "Claude 3.5 Sonnet".to_string(),
                desc: "High performance and reasoning capabilities".to_string(),
                efforts: vec![],
            },
        ])
    }
}
