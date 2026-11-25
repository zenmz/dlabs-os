use std::sync::{Arc, RwLock};

use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct AiConfigService {
    config: Arc<RwLock<Value>>,
}

impl Default for AiConfigService {
    fn default() -> Self {
        Self::new()
    }
}

impl AiConfigService {
    pub const PROVIDERS: [&'static str; 2] = ["claude", "codex"];

    pub fn new() -> Self {
        Self {
            config: Arc::new(RwLock::new(Self::defaults())),
        }
    }

    pub fn defaults() -> Value {
        json!({
            "enabled": true,
            "default_provider": "claude",
            "providers": {
                "claude": {
                    "default_model": "claude-3-5-sonnet-20241022",
                    "models": [
                        "claude-3-5-sonnet-20241022",
                        "claude-3-5-haiku-20241022",
                        "claude-3-opus-20240229"
                    ]
                },
                "codex": {
                    "default_model": "gpt-4o",
                    "models": [
                        "gpt-4o",
                        "gpt-4o-mini",
                        "o1-preview",
                        "o1-mini"
                    ]
                }
            },
            "mcp_endpoints": []
        })
    }

    pub fn get(&self) -> Value {
        self.config.read().map(|g| g.clone()).unwrap_or_else(|_| Self::defaults())
    }

    pub fn update(&self, new_data: Value) -> Value {
        if let Ok(mut g) = self.config.write()
            && let Some(obj) = new_data.as_object()
        {
            for (k, v) in obj {
                g[k] = v.clone();
            }
        }
        self.get()
    }

    pub fn candidate_paths(&self, provider: &str) -> Vec<String> {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/Users/zen".to_string());
        match provider {
            "claude" => vec![
                format!("{home}/.local/bin/claude"),
                format!("{home}/.nvm/versions/node/current/bin/claude"),
                "/opt/homebrew/bin/claude".to_string(),
                "/usr/local/bin/claude".to_string(),
            ],
            "codex" => vec![
                format!("{home}/.local/bin/codex"),
                "/opt/homebrew/bin/codex".to_string(),
                "/usr/local/bin/codex".to_string(),
            ],
            _ => Vec::new(),
        }
    }

    pub fn binary_path(&self, provider: &str) -> Option<String> {
        self.candidate_paths(provider)
            .into_iter()
            .find(|path| std::path::Path::new(path).exists())
    }

    pub fn provider_status(&self) -> Value {
        let claude_bin = self.binary_path("claude");
        let codex_bin = self.binary_path("codex");

        json!({
            "claude": {
                "label": "Claude Code",
                "binary": claude_bin,
                "available": claude_bin.is_some(),
                "models": ["claude-3-5-sonnet-20241022", "claude-3-5-haiku-20241022"],
                "searched_paths": self.candidate_paths("claude"),
            },
            "codex": {
                "label": "OpenAI / Codex",
                "binary": codex_bin,
                "available": codex_bin.is_some(),
                "models": ["gpt-4o", "gpt-4o-mini"],
                "searched_paths": self.candidate_paths("codex"),
            }
        })
    }
}
