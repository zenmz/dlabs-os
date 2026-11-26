//! AiChat settings: guard limits, provider choices and the daily cost accumulators.

use crate::host::host;
use crate::support::{RateLimiter, cache_add, cache_float, today};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const EFFORT_LEVELS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

pub const PROVIDERS: [&str; 3] = ["claude", "agy", "codex"];

const CONFIG_KEY: &str = "ai_chat_config";

pub fn provider_label(provider: &str) -> &'static str {
    match provider {
        "agy" => "Antigravity",
        "codex" => "Codex",
        _ => "Claude Code",
    }
}

/// The provider when it is one we know, else Claude.
pub fn known_provider(provider: &str) -> &'static str {
    PROVIDERS.iter().copied().find(|p| *p == provider).unwrap_or("claude")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ProviderSettings {
    pub models: Vec<String>,
    pub default_model: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuardConfig {
    pub enabled: bool,
    pub rate_per_minute: u32,
    pub daily_cost_cap: f64,
    /// Display-only: cost is always computed and stored in USD.
    pub currency: String,
    pub usd_to_idr_rate: f64,
    pub default_provider: String,
    /// Peers are answered only by a provider that keeps them away from the owner's data and money.
    pub isolated_provider: String,
    pub system_message: String,
    pub timeout: u64,
    pub contact_rate_per_minute: u32,
    pub contact_global_rate_per_minute: u32,
    pub contact_daily_cost_cap: f64,
    /// The model the DChat assistant answers contacts with (isolated models: haiku or sonnet).
    pub dchat_model: String,
    pub providers: BTreeMap<String, ProviderSettings>,
}

impl Default for GuardConfig {
    fn default() -> Self {
        let provider = |models: &[&str], default_model: &str| ProviderSettings {
            models: models.iter().map(|m| m.to_string()).collect(),
            default_model: default_model.to_string(),
        };
        Self {
            enabled: false,
            rate_per_minute: 12,
            daily_cost_cap: 5.0,
            currency: "usd".into(),
            usd_to_idr_rate: 16300.0,
            default_provider: "claude".into(),
            isolated_provider: "claude".into(),
            system_message: String::new(),
            timeout: 600,
            contact_rate_per_minute: 6,
            contact_global_rate_per_minute: 30,
            contact_daily_cost_cap: 1.0,
            dchat_model: "sonnet".into(),
            providers: BTreeMap::from([
                ("claude".to_string(), provider(&["sonnet", "opus"], "sonnet")),
                ("agy".to_string(), provider(&[], "gemini-3.8-flash-medium")),
                ("codex".to_string(), provider(&["gpt-5.5", "gpt-5.4", "gpt-5.4-mini"], "gpt-5.5")),
            ]),
        }
    }
}

impl GuardConfig {
    pub fn provider(&self, provider: &str) -> ProviderSettings {
        self.providers.get(provider).cloned().unwrap_or_default()
    }

    /// New owner chats run on the default provider.
    pub fn owner_provider(&self) -> &'static str {
        known_provider(&self.default_provider)
    }
}

pub struct SettingsStore;

impl SettingsStore {
    pub fn get_config() -> GuardConfig {
        let mut cfg = GuardConfig::default();

        // 1. Read setting("ai") from core if present
        if let Some(ai_str) = host().setting("ai") {
            if let Ok(ai_val) = serde_json::from_str::<serde_json::Value>(&ai_str) {
                if let Some(en) = ai_val.get("enabled").and_then(serde_json::Value::as_bool) {
                    cfg.enabled = en;
                }
                if let Some(dp) = ai_val.get("default_provider").and_then(serde_json::Value::as_str) {
                    cfg.default_provider = known_provider(dp).to_string();
                }
                if let Some(ip) = ai_val.get("isolated_provider").and_then(serde_json::Value::as_str) {
                    cfg.isolated_provider = known_provider(ip).to_string();
                }
                if let Some(sm) = ai_val.get("system_message").and_then(serde_json::Value::as_str) {
                    cfg.system_message = sm.to_string();
                }
                if let Some(to) = ai_val.get("timeout").and_then(serde_json::Value::as_u64) {
                    cfg.timeout = to;
                }
                if let Some(providers_val) = ai_val.get("providers").and_then(serde_json::Value::as_object) {
                    for (name, p_val) in providers_val {
                        let entry = cfg.providers.entry(name.clone()).or_default();
                        if let Some(dm) = p_val.get("default_model").and_then(serde_json::Value::as_str) {
                            if !dm.trim().is_empty() {
                                entry.default_model = dm.to_string();
                            }
                        }
                        if let Some(models) = p_val.get("models").and_then(serde_json::Value::as_array) {
                            let list: Vec<String> = models.iter().filter_map(serde_json::Value::as_str).map(String::from).collect();
                            if !list.is_empty() {
                                entry.models = list;
                            }
                        }
                    }
                }
                // Adopt any guard settings if present in core ai setting
                if let Some(rpm) = ai_val.get("rate_per_minute").and_then(serde_json::Value::as_u64) {
                    cfg.rate_per_minute = rpm as u32;
                }
                if let Some(cap) = ai_val.get("daily_cost_cap").and_then(serde_json::Value::as_f64) {
                    cfg.daily_cost_cap = cap;
                }
                if let Some(cur) = ai_val.get("currency").and_then(serde_json::Value::as_str) {
                    cfg.currency = cur.to_string();
                }
                if let Some(rate) = ai_val.get("usd_to_idr_rate").and_then(serde_json::Value::as_f64) {
                    cfg.usd_to_idr_rate = rate;
                }
                if let Some(crpm) = ai_val.get("contact_rate_per_minute").and_then(serde_json::Value::as_u64) {
                    cfg.contact_rate_per_minute = crpm as u32;
                }
                if let Some(cgrpm) = ai_val.get("contact_global_rate_per_minute").and_then(serde_json::Value::as_u64) {
                    cfg.contact_global_rate_per_minute = cgrpm as u32;
                }
                if let Some(ccap) = ai_val.get("contact_daily_cost_cap").and_then(serde_json::Value::as_f64) {
                    cfg.contact_daily_cost_cap = ccap;
                }
                if let Some(dm) = ai_val.get("dchat_model").and_then(serde_json::Value::as_str) {
                    cfg.dchat_model = dm.to_string();
                }
            }
        } else if let Some(raw) = host().kv_get(CONFIG_KEY) {
            // One-time migration from legacy local KV into core setting("ai"), then clear KV.
            if let Ok(c) = serde_json::from_str::<GuardConfig>(&raw) {
                cfg = c;
                for (name, defaults) in GuardConfig::default().providers {
                    cfg.providers.entry(name).or_insert(defaults);
                }
                if Self::update_config(&cfg).is_ok() {
                    let _ = host().kv_delete(CONFIG_KEY);
                }
            }
        }

        // providers stored before a provider existed still get its defaults
        for (name, defaults) in GuardConfig::default().providers {
            cfg.providers.entry(name).or_insert(defaults);
        }
        cfg
    }

    pub fn update_config(cfg: &GuardConfig) -> Result<(), String> {
        let raw = serde_json::to_string(cfg).map_err(|e| e.to_string())?;
        let core_port = crate::service::kernel_port("core", 5758);
        let url = format!("http://127.0.0.1:{core_port}/api/ai/config");
        let headers = [
            ("content-type", "application/json"),
            ("accept", "application/json"),
            ("x-dlabsos-request", "1"),
        ];

        let reply = host().http("PUT", &url, &headers, Some(raw.as_bytes()))?;
        if reply.failed() {
            return Err(format!(
                "core refused AI config update (HTTP {}): {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        let _ = host().kv_delete(CONFIG_KEY);
        Ok(())
    }

    pub fn daily_cost_key() -> String {
        format!("ai-chat:cost:{}", today())
    }

    pub fn contact_daily_cost_key() -> String {
        format!("ai-chat:contact-cost:{}", today())
    }

    pub fn get_spent_today() -> f64 {
        cache_float(&Self::daily_cost_key())
    }

    pub fn contact_spent_today() -> f64 {
        cache_float(&Self::contact_daily_cost_key())
    }

    pub fn add_cost(cost: f64, contact: bool) {
        if cost > 0.0 {
            cache_add(&if contact { Self::contact_daily_cost_key() } else { Self::daily_cost_key() }, cost);
        }
    }

    /// Owner anti-flood: `Err(seconds)` to wait when the per-session limit is reached.
    pub fn check_rate_limit(session_id: &str, limit_per_minute: u32) -> Result<(), i64> {
        if limit_per_minute == 0 {
            return Ok(());
        }
        let key = format!("ai-chat:{session_id}");
        if RateLimiter::too_many_attempts(&key, i64::from(limit_per_minute)) {
            return Err(RateLimiter::available_in(&key).max(1));
        }
        RateLimiter::hit(&key, 60);
        Ok(())
    }
}
