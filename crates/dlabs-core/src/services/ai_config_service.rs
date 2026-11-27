use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use dlabs_agent::provider::binaries;
use serde_json::{Map, Value, json};

/// AI provider settings (`ai` setting) and CLI discovery for Claude Code, Antigravity and Codex.
#[derive(Debug, Clone)]
pub struct AiConfigService {
    home: PathBuf,
    config: Arc<RwLock<Value>>,
}

impl Default for AiConfigService {
    fn default() -> Self {
        Self::new()
    }
}

impl AiConfigService {
    pub const PROVIDERS: [&'static str; 3] = ["claude", "agy", "codex"];
    /// Codex is never pointed at the user's own `~/.codex`: its rules could run commands unsandboxed.
    pub const CODEX_HOME: &'static str = ".codex-dlabsos";

    pub fn new() -> Self {
        Self::with_home(binaries::home_dir())
    }

    /// Reads the CLIs' own settings (models) under `home`.
    pub fn with_home(home: impl Into<PathBuf>) -> Self {
        let home = home.into();
        let defaults = defaults(&home);
        Self { home, config: Arc::new(RwLock::new(defaults)) }
    }

    pub fn label(provider: &str) -> &'static str {
        match provider {
            "agy" => "Antigravity",
            "codex" => "Codex",
            _ => "Claude Code",
        }
    }

    /// The provider when it is one we know, else Claude.
    pub fn known_provider(provider: Option<&str>) -> &'static str {
        Self::PROVIDERS.iter().copied().find(|p| Some(*p) == provider).unwrap_or("claude")
    }

    pub fn defaults(&self) -> Value {
        defaults(&self.home)
    }

    pub fn get(&self) -> Value {
        self.config.read().map(|g| g.clone()).unwrap_or_else(|_| self.defaults())
    }

    /// Adopts the persisted `ai` setting over the defaults (startup); a non-object is ignored.
    pub fn load(&self, stored: &Value) {
        let mut config = self.defaults();
        if stored.is_object() {
            merge(&mut config, stored);
        }
        if let Ok(mut g) = self.config.write() {
            *g = config;
        }
    }

    pub fn update(&self, data: Value) -> Value {
        let mut config = self.get();
        merge(&mut config, &data);
        let endpoints = config.get("mcp_endpoints").and_then(Value::as_array).cloned().unwrap_or_default();
        config["mcp_endpoints"] = Value::Array(normalize_mcp_endpoints(&endpoints));
        for provider in Self::PROVIDERS {
            if let Some(given) = data.get("providers").and_then(|p| p.get(provider)) {
                config["providers"][provider]["models"] = given.get("models").cloned().unwrap_or_else(|| json!([]));
                if let Some(default_model) = given.get("default_model") {
                    config["providers"][provider]["default_model"] = default_model.clone();
                }
            }
            let models = config["providers"][provider]["models"].as_array().cloned().unwrap_or_default();
            config["providers"][provider]["models"] = json!(normalize_models(models.iter().filter_map(Value::as_str)));
        }
        if let Ok(mut g) = self.config.write() {
            *g = config.clone();
        }
        config
    }

    /// Diagnostics: the common install paths searched (PATH is reported separately).
    pub fn candidate_paths(&self, provider: &str) -> Vec<String> {
        binaries::candidate_dirs(provider)
            .iter()
            .flat_map(|dir| binaries::names(provider).into_iter().map(move |n| dir.join(n).to_string_lossy().into_owned()))
            .collect()
    }

    /// The configured `binary_path` when runnable, else the usual install dirs and PATH.
    pub fn binary_path(&self, provider: &str) -> Option<String> {
        let config = self.get();
        let configured = config["providers"][provider]["binary_path"].as_str().unwrap_or("").trim().to_string();
        if !configured.is_empty() && binaries::is_runnable(Path::new(&configured)) {
            return Some(configured);
        }
        binaries::resolve(provider, None).map(|p| p.to_string_lossy().into_owned())
    }

    /// `DLABS_CODEX_HOME` wins, else a dedicated home under the profile this service was built for.
    pub fn codex_home(&self) -> PathBuf {
        std::env::var("DLABS_CODEX_HOME")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.home.join(Self::CODEX_HOME))
    }

    pub fn detect_models(&self, provider: &str) -> Vec<String> {
        detect_models(&self.home, provider, &self.codex_home())
    }

    /// Why a provider cannot run right now; `None` when it can.
    pub fn unavailable_reason(&self, provider: &str) -> Option<&'static str> {
        if self.binary_path(provider).is_none() {
            return Some("not_installed");
        }
        if provider == "codex" && !self.codex_home().join("auth.json").is_file() {
            return Some("needs_own_login");
        }
        None
    }

    pub fn provider_status(&self) -> Value {
        let path_env = std::env::var("PATH").unwrap_or_default();
        let status: Map<String, Value> = Self::PROVIDERS
            .iter()
            .map(|provider| {
                let binary = self.binary_path(provider);
                let reason = self.unavailable_reason(provider);
                let mut entry = json!({
                    "label": Self::label(provider),
                    "available": reason.is_none(),
                    "reason": reason,
                    "binary": binary,
                    "models": self.detect_models(provider),
                    "searched_paths": self.candidate_paths(provider),
                    "path_env": path_env,
                });
                // The WASM guest cannot compute the codex home, so the core reports it.
                if *provider == "codex" {
                    entry["home"] = json!(self.codex_home().to_string_lossy().into_owned());
                }
                (provider.to_string(), entry)
            })
            .collect();
        Value::Object(status)
    }
}

/// The same resolution `AiConfigService::codex_home` uses, available where only the home is known.
fn codex_home_of(home: &Path) -> PathBuf {
    std::env::var("DLABS_CODEX_HOME")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(AiConfigService::CODEX_HOME))
}

fn defaults(home: &Path) -> Value {
    let codex_home = codex_home_of(home);
    json!({
        "enabled": false,
        "default_provider": "claude",
        // agent-mesh answers for peers; aichatd refuses a provider without the isolation guarantees
        "isolated_provider": "claude",
        "timeout": 600,
        "system_message": "",
        "mcp_endpoints": [],
        "providers": {
            "claude": {
                "default_model": "sonnet",
                "models": detect_models(home, "claude", &codex_home),
                "binary_path": "",
            },
            "agy": {
                "default_model": agy_models(home).into_iter().next().unwrap_or_else(|| "gemini-3.8-flash-medium".into()),
                "models": detect_models(home, "agy", &codex_home),
                "binary_path": "",
            },
            "codex": {
                "default_model": Some(codex_default_model(&codex_home)).filter(|m| !m.is_empty()).unwrap_or_else(|| "gpt-5.5".into()),
                "models": detect_models(home, "codex", &codex_home),
                "binary_path": "",
            },
        },
    })
}

/// Objects merge key by key; anything else is replaced.
fn merge(base: &mut Value, data: &Value) {
    match (base, data) {
        (Value::Object(b), Value::Object(d)) => {
            for (k, v) in d {
                match b.get_mut(k) {
                    Some(existing) if existing.is_object() && v.is_object() => merge(existing, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, d) => *b = d.clone(),
    }
}

pub fn normalize_models<'a>(models: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in models.into_iter().map(str::trim).filter(|m| !m.is_empty()) {
        if !out.iter().any(|o| o == m) {
            out.push(m.to_string());
        }
    }
    out
}

fn normalize_mcp_endpoints(endpoints: &[Value]) -> Vec<Value> {
    endpoints
        .iter()
        .filter(|e| e.is_object())
        .filter_map(|e| {
            let field = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
            let (name, url) = (field("name"), field("url"));
            if (name.is_empty() && url.is_empty()) || is_local_mcp_url(&url) {
                return None;
            }
            Some(json!({"name": name, "url": url, "bearer_token_env": field("bearer_token_env")}))
        })
        .collect()
}

/// This node's own MCP servers already join the assistant with its session; a second copy would skip that tracking.
pub fn is_local_mcp_url(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else { return false };
    if !parsed.path().starts_with("/mcp/") {
        return false;
    }
    let host = parsed.host_str().unwrap_or("").trim_matches(|c| c == '[' || c == ']').to_lowercase();
    host == "localhost" || host == "::1" || host == "0.0.0.0" || host.starts_with("127.") || host.ends_with(".localhost")
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn detect_models(home: &Path, provider: &str, codex_home: &Path) -> Vec<String> {
    match provider {
        "claude" => claude_models(home),
        "agy" => agy_models(home),
        "codex" => codex_models(codex_home),
        _ => Vec::new(),
    }
}

fn claude_models(home: &Path) -> Vec<String> {
    let mut models = vec!["sonnet".to_string(), "opus".to_string()];
    if let Some(settings) = read_json(&home.join(".claude/settings.json")) {
        for key in ["model", "defaultModel"] {
            if let Some(m) = settings.get(key).and_then(Value::as_str).map(str::trim).filter(|m| !m.is_empty()) {
                models.insert(0, m.to_string());
            }
        }
    }
    normalize_models(models.iter().map(String::as_str))
}

/// The model the user last picked in the agy CLI; the full list comes from aichatd (`agy models`).
fn agy_models(home: &Path) -> Vec<String> {
    let name = read_json(&home.join(".gemini/antigravity-cli/settings.json"))
        .and_then(|s| s.get("model").and_then(Value::as_str).map(|m| m.trim().to_lowercase()))
        .unwrap_or_default();
    // settings.json keeps the display name ("Gemini 4 Hydrogen (Medium)"); `agy models` ids are its slug
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() { Vec::new() } else { vec![slug] }
}

fn codex_default_model(codex_home: &Path) -> String {
    let Ok(contents) = std::fs::read_to_string(codex_home.join("config.toml")) else { return String::new() };
    contents
        .lines()
        .filter_map(|line| line.strip_prefix("model"))
        .filter_map(|rest| rest.trim_start().strip_prefix('='))
        .filter_map(|rest| rest.trim().strip_prefix('"').and_then(|r| r.split('"').next()))
        .map(|m| m.trim().to_string())
        .next()
        .unwrap_or_default()
}

fn codex_models(codex_home: &Path) -> Vec<String> {
    let mut models: Vec<String> = read_json(&codex_home.join("models_cache.json"))
        .and_then(|j| j.get("models").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter(|m| m.get("visibility").and_then(Value::as_str).unwrap_or("list") == "list")
        .filter_map(|m| m.get("slug").and_then(Value::as_str).map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    let default = codex_default_model(codex_home);
    if !default.is_empty() {
        models.insert(0, default);
    }
    if models.is_empty() {
        models = vec!["gpt-5.5".into(), "gpt-5.4".into(), "gpt-5.4-mini".into()];
    }
    normalize_models(models.iter().map(String::as_str))
}
