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
            enabled: true,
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
        let mut cfg: GuardConfig = host().kv_get(CONFIG_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        // providers stored before a provider existed still get its defaults
        for (name, defaults) in GuardConfig::default().providers {
            cfg.providers.entry(name).or_insert(defaults);
        }
        cfg
    }

    pub fn update_config(cfg: &GuardConfig) -> Result<(), String> {
        let raw = serde_json::to_string(cfg).map_err(|e| e.to_string())?;
        host().kv_set(CONFIG_KEY, &raw, None)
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
