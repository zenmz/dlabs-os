//! AiChat settings, guard config, rate-limiting, and cost caps.

use chrono::Utc;
use dlabs_plugin_sdk::capabilities::kv;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const DEFAULT_MODELS: &[&str] = &[
    "claude-3-5-sonnet-20241022",
    "claude-3-5-haiku-20241022",
    "claude-3-opus-20240229",
];

pub const EFFORT_LEVELS: &[&str] = &["low", "medium", "high"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardConfig {
    pub rate_per_minute: u32,
    pub daily_cost_cap: f64,
    pub currency: String,
    pub usd_to_idr_rate: f64,
    pub default_provider: String,
    pub default_model: String,
    pub system_message: String,
    pub enabled: bool,
}

impl Default for GuardConfig {
    fn default() -> Self {
        Self {
            rate_per_minute: 12,
            daily_cost_cap: 5.0,
            currency: "usd".to_string(),
            usd_to_idr_rate: 16000.0,
            default_provider: "claude".to_string(),
            default_model: "claude-3-5-sonnet-20241022".to_string(),
            system_message: String::new(),
            enabled: true,
        }
    }
}

pub struct SettingsStore;

impl SettingsStore {
    pub fn get_config() -> GuardConfig {
        kv::get_json::<GuardConfig>("ai_chat_config")
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn update_config(cfg: &GuardConfig) -> Result<(), String> {
        kv::set_json("ai_chat_config", cfg, None)
    }

    pub fn daily_cost_key() -> String {
        let today = Utc::now().format("%Y-%m-%d").to_string();
        format!("ai-chat:cost:{today}")
    }

    pub fn get_spent_today() -> f64 {
        let key = Self::daily_cost_key();
        kv::get(&key)
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0)
    }

    pub fn add_cost(cost: f64) {
        if cost <= 0.0 {
            return;
        }
        let key = Self::daily_cost_key();
        let curr = Self::get_spent_today();
        let new_total = curr + cost;
        let _ = kv::set(&key, &new_total.to_string(), None);
    }

    /// Checks rate limit for a session. Returns Ok(()) if allowed, or Err(seconds_to_wait) if limited.
    pub fn check_rate_limit(session_id: &str, limit_per_minute: u32) -> Result<(), u64> {
        if limit_per_minute == 0 {
            return Ok(());
        }

        let now_minute = Utc::now().timestamp() / 60;
        let key = format!("ai-chat:rate:{session_id}:{now_minute}");
        let current_count: u32 = kv::get(&key)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);

        if current_count >= limit_per_minute {
            let now_sec = Utc::now().timestamp();
            let sec_remaining = 60 - (now_sec % 60);
            return Err(sec_remaining as u64);
        }

        let _ = kv::set(&key, &(current_count + 1).to_string(), Some(120));
        Ok(())
    }

    pub fn payload() -> Value {
        let cfg = Self::get_config();
        let spent = Self::get_spent_today();

        json!({
            "enabled": cfg.enabled,
            "connection": {
                "daemon_running": true,
                "claude_cli": "claude",
                "claude_detected": true,
                "auth": "logged_in",
                "active_sessions": 1,
            },
            "rate_per_minute": cfg.rate_per_minute,
            "daily_cost_cap": cfg.daily_cost_cap,
            "currency": cfg.currency,
            "usd_to_idr_rate": cfg.usd_to_idr_rate,
            "spent_today": spent,
            "default_provider": cfg.default_provider,
            "system_message": cfg.system_message,
            "providers": {
                "claude": {
                    "label": "Claude Code",
                    "models": DEFAULT_MODELS,
                    "default_model": cfg.default_model,
                    "available": true,
                    "binary": "claude",
                },
                "codex": {
                    "label": "Codex",
                    "models": [],
                    "default_model": "",
                    "available": false,
                    "binary": "",
                }
            }
        })
    }
}
