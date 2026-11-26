use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use super::ai_config_service::AiConfigService;

/// One-shot prompt to aichatd; `None` on any failure so callers can fall back.
#[derive(Debug, Clone)]
pub struct AiOneShotService {
    config: Arc<AiConfigService>,
    aichatd: String,
    http: reqwest::Client,
}

impl AiOneShotService {
    pub fn new(config: Arc<AiConfigService>) -> Self {
        Self { config, aichatd: "http://127.0.0.1:3037".into(), http: reqwest::Client::new() }
    }

    /// Base URL of aichatd (the in-process agent runtime port).
    pub fn with_aichatd(mut self, base: impl Into<String>) -> Self {
        self.aichatd = base.into().trim_end_matches('/').to_string();
        self
    }

    /// The `/messages` body: a throwaway session without MCP or persona; a non-Claude one-shot only writes text, so it gets no tools at all.
    pub fn request_body(&self, text: &str, model: Option<&str>) -> Value {
        let conf = self.config.get();
        let provider = AiConfigService::known_provider(conf["default_provider"].as_str());
        let model = model
            .map(str::to_string)
            .or_else(|| conf["providers"][provider]["default_model"].as_str().map(str::to_string))
            .filter(|m| !m.is_empty());
        let mut body = json!({
            "text": text,
            "started": false,
            "model": model,
            "effort": null,
            "append_prompt": null,
            "mcp_servers": {},
        });
        if provider != "claude" {
            body["provider"] = json!(provider);
            body["tools"] = json!([]);
            body["ephemeral"] = json!(true);
        }
        body
    }

    pub async fn prompt(&self, text: &str, model: Option<&str>) -> Option<String> {
        if !self.config.get()["enabled"].as_bool().unwrap_or(false) {
            return None;
        }
        let session = uuid::Uuid::new_v4();
        let response = self
            .http
            .post(format!("{}/v1/sessions/{session}/messages", self.aichatd))
            .timeout(Duration::from_secs(120))
            .json(&self.request_body(text, model))
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let reply = response.json::<Value>().await.ok()?["reply"].as_str().unwrap_or("").trim().to_string();
        (!reply.is_empty()).then_some(reply)
    }
}
