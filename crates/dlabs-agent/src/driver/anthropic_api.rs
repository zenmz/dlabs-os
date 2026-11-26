//! Anthropic Messages API direct fallback driver with SSE streaming.

use super::AgentDriver;
use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::types::{
    AgentEvent, ContentBlock, Message, ModelInfo, Role, SessionConfig, TokenUsage, TurnResult,
};
use async_trait::async_trait;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const DEFAULT_API_ENDPOINT: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const DEFAULT_MODEL: &str = "claude-3-5-sonnet-20241022";

/// Fallback driver calling the Anthropic Messages API directly.
#[derive(Debug, Clone)]
pub struct AnthropicApiDriver {
    pub client: reqwest::Client,
    pub api_key: Option<String>,
    pub endpoint: String,
}

impl AnthropicApiDriver {
    pub fn new(api_key: Option<String>) -> Self {
        Self {
            client: reqwest::Client::new(),
            api_key,
            endpoint: DEFAULT_API_ENDPOINT.to_string(),
        }
    }

    pub fn with_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }

    fn resolve_api_key(&self, config: &SessionConfig) -> Result<String, AgentError> {
        if let Some(ref key) = config.api_key {
            return Ok(key.clone());
        }
        if let Some(ref key) = self.api_key {
            return Ok(key.clone());
        }
        if let Ok(key) = std::env::var("ANTHROPIC_API_KEY")
            && !key.trim().is_empty() {
                return Ok(key);
            }
        Err(AgentError::Auth(
            "Anthropic API key not provided and ANTHROPIC_API_KEY not set in environment"
                .to_string(),
        ))
    }
}

#[derive(Serialize)]
struct ApiMessage {
    role: String,
    content: serde_json::Value,
}

#[derive(Serialize)]
struct ApiRequest {
    model: String,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    stream: bool,
    messages: Vec<ApiMessage>,
}

#[derive(Deserialize)]
struct SseGeneric {
    #[serde(rename = "type")]
    event_type: String,
    #[serde(default)]
    message: Option<SseMessageStart>,
    #[serde(default)]
    content_block: Option<SseContentBlock>,
    #[serde(default)]
    delta: Option<SseDelta>,
    #[serde(default)]
    usage: Option<SseUsage>,
    #[serde(default)]
    error: Option<SseError>,
}

#[derive(Deserialize)]
struct SseMessageStart {
    #[serde(default)]
    usage: Option<SseUsage>,
}

#[derive(Deserialize)]
struct SseContentBlock {
    #[serde(rename = "type")]
    block_type: String,
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct SseDelta {
    #[serde(rename = "type", default)]
    delta_type: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    partial_json: Option<String>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Deserialize, Default)]
struct SseUsage {
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct SseError {
    message: String,
}

#[async_trait]
impl AgentDriver for AnthropicApiDriver {
    async fn run_turn(
        &self,
        config: &SessionConfig,
        history: &[Message],
        prompt: &str,
        event_tx: mpsc::Sender<AgentEvent>,
        cancel: CancellationToken,
        permission_checker: Option<Arc<dyn PermissionChecker>>,
    ) -> Result<TurnResult, AgentError> {
        let api_key = self.resolve_api_key(config)?;

        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            "x-api-key",
            HeaderValue::from_str(&api_key)
                .map_err(|e| AgentError::Auth(format!("Invalid API key header: {e}")))?,
        );
        headers.insert(
            "anthropic-version",
            HeaderValue::from_static(ANTHROPIC_VERSION),
        );

        let mut messages = Vec::new();
        for msg in history {
            let role_str = match msg.role {
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::System => "user",
            };
            let mut parts = Vec::new();
            for block in &msg.content {
                match block {
                    ContentBlock::Text { text } => {
                        parts.push(serde_json::json!({
                            "type": "text",
                            "text": text,
                        }));
                    }
                    ContentBlock::ToolUse { id, name, input } => {
                        parts.push(serde_json::json!({
                            "type": "tool_use",
                            "id": id,
                            "name": name,
                            "input": input,
                        }));
                    }
                    ContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        is_error,
                    } => {
                        parts.push(serde_json::json!({
                            "type": "tool_result",
                            "tool_use_id": tool_use_id,
                            "content": content,
                            "is_error": is_error,
                        }));
                    }
                }
            }
            messages.push(ApiMessage {
                role: role_str.to_string(),
                content: serde_json::Value::Array(parts),
            });
        }

        // Add current user prompt
        messages.push(ApiMessage {
            role: "user".to_string(),
            content: serde_json::json!([{"type": "text", "text": prompt}]),
        });

        let req_body = ApiRequest {
            model: config
                .model
                .clone()
                .unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            max_tokens: 4096,
            system: config.system_prompt.clone(),
            stream: true,
            messages,
        };

        let request = self
            .client
            .post(&self.endpoint)
            .headers(headers)
            .json(&req_body);

        let response = tokio::select! {
            _ = cancel.cancelled() => {
                let _ = event_tx.send(AgentEvent::Done {
                    stop_reason: Some("cancelled".to_string()),
                    cancelled: true,
                }).await;
                return Err(AgentError::Cancelled);
            }
            res = request.send() => {
                res.map_err(|e| AgentError::Api(format!("Request send failed: {e}")))?
            }
        };

        if !response.status().is_success() {
            let status = response.status();
            let err_body = response.text().await.unwrap_or_default();
            return Err(AgentError::Api(format!(
                "Anthropic API returned status {status}: {err_body}"
            )));
        }

        let mut stream = response.bytes_stream();
        let mut buffer = String::new();

        let mut reply = String::new();
        let mut total_input_tokens = 0u64;
        let mut total_output_tokens = 0u64;
        let mut active_tool_id = String::new();
        let mut active_tool_name = String::new();
        let mut active_tool_json = String::new();

        loop {
            let chunk_opt = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = event_tx.send(AgentEvent::Done {
                        stop_reason: Some("cancelled".to_string()),
                        cancelled: true,
                    }).await;
                    return Err(AgentError::Cancelled);
                }
                item = stream.next() => item,
            };

            let Some(chunk_res) = chunk_opt else {
                break;
            };

            let chunk = chunk_res.map_err(|e| AgentError::Api(format!("Stream error: {e}")))?;
            let text = String::from_utf8_lossy(&chunk);
            buffer.push_str(&text);

            while let Some(pos) = buffer.find('\n') {
                let line = buffer[..pos].trim().to_string();
                buffer.drain(..=pos);

                if line.is_empty() || line.starts_with(':') {
                    continue;
                }

                if let Some(json_str) = line.strip_prefix("data:") {
                    let trimmed = json_str.trim();
                    if trimmed == "[DONE]" {
                        break;
                    }

                    if let Ok(event) = serde_json::from_str::<SseGeneric>(trimmed) {
                        match event.event_type.as_str() {
                            "message_start" => {
                                if let Some(msg) = event.message
                                    && let Some(u) = msg.usage {
                                        total_input_tokens = u.input_tokens.unwrap_or(0);
                                    }
                            }
                            "content_block_start" => {
                                if let Some(cb) = event.content_block
                                    && cb.block_type == "tool_use" {
                                        active_tool_id = cb.id.unwrap_or_default();
                                        active_tool_name = cb.name.unwrap_or_default();
                                        active_tool_json.clear();
                                    }
                            }
                            "content_block_delta" => {
                                if let Some(delta) = event.delta {
                                    if let Some(t) = delta.text {
                                        reply.push_str(&t);
                                        let _ = event_tx.send(AgentEvent::TextDelta { delta: t }).await;
                                    } else if let Some(pj) = delta.partial_json {
                                        active_tool_json.push_str(&pj);
                                    }
                                }
                            }
                            "content_block_stop" => {
                                if !active_tool_id.is_empty() {
                                    let input_val = serde_json::from_str(&active_tool_json)
                                        .unwrap_or_else(|_| serde_json::json!({}));

                                    if let Some(ref checker) = permission_checker {
                                        let decision = checker
                                            .check_tool_permission(&active_tool_name, &input_val)
                                            .await;
                                        if !decision.is_allowed() {
                                            let reason = match decision {
                                                crate::permission::ToolDecision::Deny { reason } => {
                                                    reason
                                                }
                                                _ => "Denied".to_string(),
                                            };
                                            let _ = event_tx
                                                .send(AgentEvent::Error {
                                                    message: format!(
                                                        "Tool {active_tool_name} denied: {reason}"
                                                    ),
                                                })
                                                .await;
                                            return Err(AgentError::PermissionDenied(reason));
                                        }
                                    }

                                    let _ = event_tx
                                        .send(AgentEvent::ToolUse {
                                            id: active_tool_id.clone(),
                                            name: active_tool_name.clone(),
                                            input: input_val,
                                        })
                                        .await;

                                    active_tool_id.clear();
                                    active_tool_name.clear();
                                    active_tool_json.clear();
                                }
                            }
                            "message_delta" => {
                                if let Some(u) = event.usage
                                    && let Some(out) = u.output_tokens {
                                        total_output_tokens = out;
                                    }
                            }
                            "error" => {
                                let msg = event
                                    .error
                                    .map(|e| e.message)
                                    .unwrap_or_else(|| "Unknown Anthropic API error".to_string());
                                let _ = event_tx
                                    .send(AgentEvent::Error {
                                        message: msg.clone(),
                                    })
                                    .await;
                                return Err(AgentError::Api(msg));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        let usage = TokenUsage {
            input_tokens: total_input_tokens,
            output_tokens: total_output_tokens,
        };

        let _ = event_tx
            .send(AgentEvent::Usage {
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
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
            cost_usd: 0.0,
            usage,
            cancelled: false,
        })
    }

    async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        let key = self.resolve_api_key(&SessionConfig::default())?;
        let url = self.endpoint.trim_end_matches("/messages").to_string() + "/models";
        let resp = self
            .client
            .get(&url)
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(AgentError::Api(format!("model list request failed: {}", resp.status())));
        }
        let body: serde_json::Value = resp.json().await?;
        Ok(body
            .get("data")
            .and_then(|d| d.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|m| {
                        let id = m.get("id")?.as_str()?.to_string();
                        let name = m.get("display_name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                        Some(ModelInfo { id, name, desc: String::new(), efforts: vec![] })
                    })
                    .collect()
            })
            .unwrap_or_default())
    }
}
