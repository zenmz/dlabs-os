//! Host AI usage readers for Claude Code, Codex, Antigravity, and OpenCode.
//! Reads only local credentials/tokens that already exist on disk or in macOS Keychain,
//! never rotates refresh tokens (except Antigravity ACP Google OAuth minting into memory),
//! and caches snapshots for 60 seconds per enabled provider set.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::{DateTime, SecondsFormat, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use url::Url;

use crate::battery::{async_trait_or_box::BoxFuture, CommandRunner, SystemCommandRunner};

const CACHE_TTL: Duration = Duration::from_secs(60);
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);

pub const CLAUDE_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
pub const CODEX_USAGE_URL: &str = "https://chatgpt.com/backend-api/wham/usage";
pub const ANTIGRAVITY_PRODUCTION_URL: &str = "https://cloudcode-pa.googleapis.com";
pub const ANTIGRAVITY_DAILY_URL: &str = "https://daily-cloudcode-pa.googleapis.com";
pub const ANTIGRAVITY_TOKEN_HOST: &str = "oauth2.googleapis.com";
pub const OPENCODE_USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";

const CLAUDE_KEYCHAIN_SERVICE: &str = "Claude Code-credentials";
const ANTIGRAVITY_KEYCHAIN_SERVICE: &str = "gemini";
const ANTIGRAVITY_KEYRING_PREFIX: &str = "go-keyring-base64:";
const ANTIGRAVITY_LOAD_BODY: &str =
    r#"{"metadata":{"ideType":"ANTIGRAVITY","platform":"PLATFORM_UNSPECIFIED","pluginType":"GEMINI"}}"#;
const ANTIGRAVITY_ARGON_GROUP: &str = "Gemini 4 Argon";
const OPENCODE_PLACEHOLDER_TOLERANCE_SECS: i64 = 2;

const CODEX_SESSION_SECS: i64 = 18_000;
const CODEX_WEEK_SECS: i64 = 604_800;

/// Host OS family used to select keychain vs file credential paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsFamily {
    Darwin,
    Linux,
    Windows,
}

impl OsFamily {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Darwin
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    fn as_antigravity_os(self) -> &'static str {
        match self {
            Self::Darwin => "darwin",
            Self::Windows => "windows",
            Self::Linux => "linux",
        }
    }
}

/// Configurable paths and endpoints so production uses host locations and tests stay isolated.
#[derive(Debug, Clone)]
pub struct UsageEnvironment {
    pub os_family: OsFamily,
    pub home_dir: PathBuf,
    pub claude_dirs: Vec<PathBuf>,
    pub codex_homes: Vec<PathBuf>,
    pub opencode_data_dir: PathBuf,
    pub path_dirs: Vec<PathBuf>,
    pub current_user: Option<String>,
    pub claude_usage_url: String,
    pub codex_usage_url: String,
    pub antigravity_prod_url: String,
    pub antigravity_daily_url: String,
    pub opencode_usage_url: String,
    pub token_url_rewrite: Option<String>,
}

impl Default for UsageEnvironment {
    fn default() -> Self {
        let home_dir = resolve_home_dir();
        let claude_dirs = unique_paths(vec![
            env_nonempty("CLAUDE_CONFIG_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| home_dir.join(".claude")),
            home_dir.join(".config").join("claude"),
        ]);
        let dlabs_codex_home = env_nonempty("DLABS_CODEX_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir.join(".codex-dlabsos"));
        let codex_homes = unique_paths(vec![home_dir.join(".codex"), dlabs_codex_home]);
        let opencode_data_dir = env_nonempty("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir.join(".local").join("share"))
            .join("opencode");
        let path_dirs = collect_binary_search_dirs(&home_dir);

        Self {
            os_family: OsFamily::current(),
            home_dir,
            claude_dirs,
            codex_homes,
            opencode_data_dir,
            path_dirs,
            current_user: env_nonempty("USER").or_else(|| env_nonempty("LOGNAME")),
            claude_usage_url: CLAUDE_USAGE_URL.to_string(),
            codex_usage_url: CODEX_USAGE_URL.to_string(),
            antigravity_prod_url: ANTIGRAVITY_PRODUCTION_URL.to_string(),
            antigravity_daily_url: ANTIGRAVITY_DAILY_URL.to_string(),
            opencode_usage_url: OPENCODE_USAGE_URL.to_string(),
            token_url_rewrite: None,
        }
    }
}

impl UsageEnvironment {
    fn find_binary(&self, name: &str) -> Option<PathBuf> {
        let exts: &[&str] = if self.os_family == OsFamily::Windows {
            &["", ".exe", ".cmd", ".bat"]
        } else {
            &[""]
        };
        for dir in &self.path_dirs {
            for ext in exts {
                let candidate = dir.join(format!("{name}{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }
}

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn resolve_home_dir() -> PathBuf {
    if cfg!(target_os = "windows") {
        if let Some(p) = env_nonempty("USERPROFILE") {
            return PathBuf::from(p);
        }
    }
    if let Some(p) = env_nonempty("HOME") {
        return PathBuf::from(p);
    }
    if let Some(p) = env_nonempty("USERPROFILE") {
        return PathBuf::from(p);
    }
    directories::BaseDirs::new()
        .map(|d| d.home_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn collect_binary_search_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    if cfg!(not(target_os = "windows")) {
        for rel in [
            ".local/bin",
            ".claude/local",
            ".opencode/bin",
            ".bun/bin",
            ".npm-global/bin",
            ".volta/bin",
            ".nvm/versions/node",
        ] {
            dirs.push(home.join(rel));
        }
        for sys in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/usr/bin",
            "/bin",
        ] {
            dirs.push(PathBuf::from(sys));
        }
    }
    unique_paths(dirs)
}

fn unique_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in paths {
        if seen.insert(p.clone()) {
            out.push(p);
        }
    }
    out
}

/// Wire snapshot returned by `GET /api/ai-usage`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AiUsageSnapshot {
    pub updated_at: String,
    pub providers: Vec<ProviderUsage>,
}

/// Usage state and limits for one provider in fixed order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProviderUsage {
    pub id: String,
    pub label: String,
    pub plan: Option<String>,
    pub installed: bool,
    pub enabled: bool,
    pub status: String,
    pub limits: Vec<UsageLimit>,
    pub error: Option<String>,
}

/// One normalized quota / rate-limit window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageLimit {
    pub id: String,
    pub label: String,
    pub used_percent: f64,
    pub resets_at: Option<String>,
    pub window_minutes: Option<i64>,
}

#[derive(Debug, Clone)]
struct ProbeResult {
    plan: Option<String>,
    status: &'static str,
    limits: Vec<UsageLimit>,
    error: Option<String>,
}

impl ProbeResult {
    fn of(status: &'static str) -> Self {
        Self {
            plan: None,
            status,
            limits: Vec::new(),
            error: None,
        }
    }

    fn with_plan(status: &'static str, plan: Option<String>) -> Self {
        Self {
            plan,
            status,
            limits: Vec::new(),
            error: None,
        }
    }

    fn ok(plan: Option<String>, limits: Vec<UsageLimit>) -> Self {
        Self {
            plan,
            status: "ok",
            limits,
            error: None,
        }
    }

    fn error(plan: Option<String>, msg: impl Into<String>) -> Self {
        Self {
            plan,
            status: "error",
            limits: Vec::new(),
            error: Some(truncate_error(&msg.into())),
        }
    }
}

fn make_limit(
    label: impl Into<String>,
    used_percent: f64,
    resets_at: Option<String>,
    window_minutes: Option<i64>,
) -> UsageLimit {
    let label = label.into();
    let clamped = (used_percent.clamp(0.0, 100.0) * 10.0).round() / 10.0;
    let normalized = if clamped == 0.0 { 0.0 } else { clamped };
    UsageLimit {
        id: snake_lower(&label),
        label,
        used_percent: normalized,
        resets_at,
        window_minutes,
    }
}

fn snake_lower(label: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !prev_sep {
            out.push('_');
            prev_sep = true;
        }
    }
    if out.ends_with('_') {
        out.pop();
    }
    out
}

fn headline_from_id(id: &str) -> String {
    title_case(id).unwrap_or_else(|| id.to_string())
}

fn title_case(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let words: Vec<String> = trimmed
        .replace(['_', '-'], " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    let head: String = first.to_uppercase().collect();
                    let tail: String = chars.as_str().to_lowercase();
                    format!("{head}{tail}")
                }
            }
        })
        .collect();
    if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    }
}

fn truncate_error(msg: &str) -> String {
    let trimmed = msg.trim();
    let mut out = String::new();
    for ch in trimmed.chars().take(160) {
        out.push(ch);
    }
    out
}

fn format_iso_value(val: Option<&Value>) -> Option<String> {
    let v = val?;
    if let Some(secs) = v.as_f64() {
        return format_unix_secs(secs.trunc() as i64);
    }
    if let Some(secs) = v.as_i64() {
        return format_unix_secs(secs);
    }
    let s = v.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    let parsed = DateTime::parse_from_rfc3339(s).ok()?;
    Some(
        parsed
            .with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Secs, true),
    )
}

fn format_unix_secs(secs: i64) -> Option<String> {
    Utc.timestamp_opt(secs, 0)
        .single()
        .map(|dt| dt.to_rfc3339_opts(SecondsFormat::Secs, true))
}

fn numeric_f64(val: Option<&Value>) -> Option<f64> {
    val.and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_i64().map(|n| n as f64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
    })
}

fn numeric_i64(val: Option<&Value>) -> Option<i64> {
    val.and_then(|v| {
        v.as_i64()
            .or_else(|| v.as_f64().map(|n| n as i64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
    })
}

#[derive(Debug, Clone, Copy)]
enum ProviderId {
    Claude,
    Codex,
    Antigravity,
    OpenCode,
}

impl ProviderId {
    const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::Antigravity, Self::OpenCode];

    fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
            Self::OpenCode => "opencode",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
            Self::OpenCode => "OpenCode",
        }
    }
}

/// Abstract HTTP transport so tests can intercept outbound HTTPS requests deterministically
/// alongside real reqwest execution against loopback servers.
pub(crate) trait HttpTransport: Send + Sync + std::fmt::Debug {
    fn get_json<'a>(
        &'a self,
        url: &'a str,
        bearer: Option<&'a str>,
        headers: &'a [(&'a str, &'a str)],
    ) -> BoxFuture<'a, Result<(u16, Value), String>>;

    fn post_json<'a>(
        &'a self,
        url: &'a str,
        bearer: &'a str,
        user_agent: &'a str,
        body: &'a str,
    ) -> BoxFuture<'a, Result<(u16, Value), String>>;

    fn post_form<'a>(
        &'a self,
        url: &'a str,
        fields: &'a [(&'a str, &'a str)],
    ) -> BoxFuture<'a, Result<(u16, Value), String>>;
}

#[derive(Debug)]
struct ReqwestTransport {
    client: reqwest::Client,
}

impl Default for ReqwestTransport {
    fn default() -> Self {
        let client = reqwest::Client::builder()
            .timeout(HTTP_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }
}

impl HttpTransport for ReqwestTransport {
    fn get_json<'a>(
        &'a self,
        url: &'a str,
        bearer: Option<&'a str>,
        headers: &'a [(&'a str, &'a str)],
    ) -> BoxFuture<'a, Result<(u16, Value), String>> {
        Box::pin(async move {
            let mut req = self.client.get(url).header("Accept", "application/json");
            if let Some(tok) = bearer {
                req = req.bearer_auth(tok);
            }
            for (k, v) in headers {
                req = req.header(*k, *v);
            }
            let resp = req.send().await.map_err(|e| format!("request failed: {e}"))?;
            let status = resp.status().as_u16();
            let val = resp.json::<Value>().await.unwrap_or(Value::Null);
            Ok((status, val))
        })
    }

    fn post_json<'a>(
        &'a self,
        url: &'a str,
        bearer: &'a str,
        user_agent: &'a str,
        body: &'a str,
    ) -> BoxFuture<'a, Result<(u16, Value), String>> {
        Box::pin(async move {
            let resp = self
                .client
                .post(url)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json")
                .header("User-Agent", user_agent)
                .bearer_auth(bearer)
                .body(body.to_string())
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?;
            let status = resp.status().as_u16();
            let val = resp.json::<Value>().await.unwrap_or(Value::Null);
            Ok((status, val))
        })
    }

    fn post_form<'a>(
        &'a self,
        url: &'a str,
        fields: &'a [(&'a str, &'a str)],
    ) -> BoxFuture<'a, Result<(u16, Value), String>> {
        Box::pin(async move {
            let resp = self
                .client
                .post(url)
                .header("Accept", "application/json")
                .form(fields)
                .send()
                .await
                .map_err(|e| format!("request failed: {e}"))?;
            let status = resp.status().as_u16();
            let val = resp.json::<Value>().await.unwrap_or(Value::Null);
            Ok((status, val))
        })
    }
}

/// Cached AI usage aggregator returning normalized provider snapshots for `GET /api/ai-usage`.
#[derive(Debug)]
pub struct UsageAggregator {
    env: UsageEnvironment,
    runner: Arc<dyn CommandRunner>,
    http: Arc<dyn HttpTransport>,
    cache: Mutex<HashMap<String, (Instant, AiUsageSnapshot)>>,
}

impl Default for UsageAggregator {
    fn default() -> Self {
        Self::new(
            UsageEnvironment::default(),
            Arc::new(SystemCommandRunner),
        )
    }
}

impl UsageAggregator {
    pub fn new(env: UsageEnvironment, runner: Arc<dyn CommandRunner>) -> Self {
        Self {
            env,
            runner,
            http: Arc::new(ReqwestTransport::default()),
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Return the snapshot for `selected` provider IDs (or all installed when `selected` is `None`),
    /// serving a 60s cache keyed by the enabled provider set unless `refresh` is `true`.
    pub async fn snapshot(&self, selected: Option<&[String]>, refresh: bool) -> AiUsageSnapshot {
        let mut states = Vec::with_capacity(ProviderId::ALL.len());
        let mut enabled_ids = Vec::new();
        for provider in ProviderId::ALL {
            let installed = self.is_installed(provider);
            let enabled = match selected {
                None => installed,
                Some(list) => list.iter().any(|id| id == provider.id()),
            };
            if enabled {
                enabled_ids.push(provider.id());
            }
            states.push((provider, installed, enabled));
        }

        let cache_key = enabled_ids.join(",");
        if !refresh {
            let guard = self.cache.lock().await;
            if let Some((captured_at, cached)) = guard.get(&cache_key) {
                if captured_at.elapsed() < CACHE_TTL {
                    return cached.clone();
                }
            }
        }

        let mut futs = Vec::with_capacity(states.len());
        for (provider, installed, enabled) in states {
            futs.push(async move {
                let probe = if !enabled {
                    ProbeResult::of("disabled")
                } else if !installed {
                    ProbeResult::of("not_installed")
                } else {
                    self.probe_provider(provider).await
                };
                ProviderUsage {
                    id: provider.id().to_string(),
                    label: provider.label().to_string(),
                    plan: probe.plan,
                    installed,
                    enabled,
                    status: probe.status.to_string(),
                    limits: probe.limits,
                    error: probe.error,
                }
            });
        }

        let providers = futures_util::future::join_all(futs).await;
        let snapshot = AiUsageSnapshot {
            updated_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            providers,
        };

        let mut guard = self.cache.lock().await;
        guard.insert(cache_key, (Instant::now(), snapshot.clone()));
        snapshot
    }

    fn is_installed(&self, provider: ProviderId) -> bool {
        match provider {
            ProviderId::Claude => self.env.find_binary("claude").is_some(),
            ProviderId::Codex => {
                self.env.find_binary("codex").is_some()
                    || self
                        .env
                        .codex_homes
                        .iter()
                        .any(|h| h.join("auth.json").is_file())
            }
            ProviderId::Antigravity => self.env.find_binary("agy").is_some(),
            ProviderId::OpenCode => self.env.find_binary("opencode").is_some(),
        }
    }

    async fn probe_provider(&self, provider: ProviderId) -> ProbeResult {
        match provider {
            ProviderId::Claude => self.read_claude().await,
            ProviderId::Codex => self.read_codex().await,
            ProviderId::Antigravity => self.read_antigravity().await,
            ProviderId::OpenCode => self.read_opencode().await,
        }
    }

    async fn read_keychain(&self, service: &str, account: Option<&str>) -> Option<String> {
        let mut args = vec!["find-generic-password", "-s", service];
        if let Some(acc) = account {
            args.push("-a");
            args.push(acc);
        }
        args.push("-w");
        let Ok(out) = self.runner.run("security", &args, HTTP_TIMEOUT).await else {
            return None;
        };
        let trimmed = out.stdout.trim();
        (out.success && !trimmed.is_empty()).then(|| trimmed.to_string())
    }

    async fn read_claude(&self) -> ProbeResult {
        let Some(creds) = self.claude_credentials().await else {
            return ProbeResult::of("auth_needed");
        };
        let plan = creds.plan.clone();
        if let Some(exp_ms) = creds.expires_at_ms {
            if exp_ms < Utc::now().timestamp_millis() {
                return ProbeResult::with_plan("auth_needed", plan);
            }
        }

        let headers = [("anthropic-beta", "oauth-2025-04-20")];
        let (status, body) = match self
            .http
            .get_json(&self.env.claude_usage_url, Some(&creds.token), &headers)
            .await
        {
            Ok(resp) => resp,
            Err(_) => {
                return ProbeResult::error(plan, "Anthropic usage endpoint unreachable");
            }
        };

        if matches!(status, 401 | 403) {
            return ProbeResult::with_plan("auth_needed", plan);
        }
        if !(200..300).contains(&status) {
            return ProbeResult::error(plan, format!("Anthropic usage endpoint answered HTTP {status}"));
        }
        let Some(obj) = body.as_object() else {
            return ProbeResult::error(plan, "Anthropic usage endpoint sent no JSON object");
        };

        let mut limits = Vec::new();
        for (id, window) in obj {
            let Some(wobj) = window.as_object() else {
                continue;
            };
            let Some(utilization) = numeric_f64(wobj.get("utilization")) else {
                continue;
            };
            let (label, minutes) = match id.as_str() {
                "five_hour" => ("Session".to_string(), Some(300)),
                "seven_day" => ("Weekly".to_string(), Some(10080)),
                "seven_day_opus" => ("Weekly Opus".to_string(), Some(10080)),
                "seven_day_sonnet" => ("Weekly Sonnet".to_string(), Some(10080)),
                other => (headline_from_id(other), None),
            };
            limits.push(make_limit(
                label,
                utilization,
                format_iso_value(wobj.get("resets_at")),
                minutes,
            ));
        }

        ProbeResult::ok(plan, limits)
    }

    async fn claude_credentials(&self) -> Option<ClaudeCreds> {
        let mut candidates: Vec<Option<String>> = Vec::new();
        if self.env.os_family == OsFamily::Darwin {
            if let Some(user) = self.env.current_user.as_deref().filter(|u| !u.is_empty()) {
                candidates.push(self.read_keychain(CLAUDE_KEYCHAIN_SERVICE, Some(user)).await);
            }
            candidates.push(self.read_keychain(CLAUDE_KEYCHAIN_SERVICE, None).await);
        }
        for dir in &self.env.claude_dirs {
            let path = dir.join(".credentials.json");
            candidates.push(std::fs::read_to_string(path).ok());
        }

        for raw in candidates.into_iter().flatten() {
            let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let Some(oauth) = parsed.get("claudeAiOauth").and_then(|v| v.as_object()) else {
                continue;
            };
            let Some(token) = oauth
                .get("accessToken")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let expires_at_ms = numeric_i64(oauth.get("expiresAt")).filter(|&ms| ms > 0);
            let plan = oauth
                .get("subscriptionType")
                .and_then(|v| v.as_str())
                .and_then(|raw_type| {
                    let lower = raw_type.trim().to_ascii_lowercase();
                    match lower.as_str() {
                        "max" => Some("Max".to_string()),
                        "pro" => Some("Pro".to_string()),
                        "team" => Some("Team".to_string()),
                        "enterprise" => Some("Enterprise".to_string()),
                        _ => title_case(raw_type),
                    }
                });
            return Some(ClaudeCreds {
                token: token.to_string(),
                expires_at_ms,
                plan,
            });
        }
        None
    }

    async fn read_codex(&self) -> ProbeResult {
        let login = match self.codex_login() {
            CodexLogin::Token { token, account_id } => (token, account_id),
            CodexLogin::ApiKey => return ProbeResult::of("no_plan"),
            CodexLogin::Missing => return ProbeResult::of("auth_needed"),
        };

        let mut headers = vec![("User-Agent", "DLabsOS")];
        let account_owned = login.1;
        if let Some(ref acct) = account_owned {
            headers.push(("ChatGPT-Account-Id", acct.as_str()));
        }

        let (status, body) = match self
            .http
            .get_json(&self.env.codex_usage_url, Some(&login.0), &headers)
            .await
        {
            Ok(resp) => resp,
            Err(_) => {
                return ProbeResult::error(None, "ChatGPT usage endpoint unreachable");
            }
        };

        if matches!(status, 401 | 403) {
            return ProbeResult::of("auth_needed");
        }
        if !(200..300).contains(&status) {
            return ProbeResult::error(None, format!("ChatGPT usage endpoint answered HTTP {status}"));
        }
        let Some(obj) = body.as_object() else {
            return ProbeResult::error(None, "ChatGPT usage endpoint sent no JSON object");
        };

        let mut limits = codex_windows(obj.get("rate_limit"), "Session", "Weekly");
        if let Some(extra) = obj.get("additional_rate_limits").and_then(|v| v.as_array()) {
            for entry in extra {
                if codex_is_spark(entry) {
                    limits.extend(codex_windows(
                        entry.get("rate_limit"),
                        "Spark",
                        "Spark Weekly",
                    ));
                    break;
                }
            }
        }

        let plan = obj
            .get("plan_type")
            .and_then(|v| v.as_str())
            .and_then(title_case);
        ProbeResult::ok(plan, limits)
    }

    fn codex_login(&self) -> CodexLogin {
        let mut saw_api_key = false;
        for home in &self.env.codex_homes {
            let Ok(raw) = std::fs::read_to_string(home.join("auth.json")) else {
                continue;
            };
            let Ok(auth) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            if let Some(tokens) = auth.get("tokens").and_then(|v| v.as_object()) {
                if let Some(token) = tokens
                    .get("access_token")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    let account_id = tokens
                        .get("account_id")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    return CodexLogin::Token {
                        token: token.to_string(),
                        account_id,
                    };
                }
            }
            if auth
                .get("OPENAI_API_KEY")
                .and_then(|v| v.as_str())
                .is_some_and(|s| !s.is_empty())
            {
                saw_api_key = true;
            }
        }
        if saw_api_key {
            CodexLogin::ApiKey
        } else {
            CodexLogin::Missing
        }
    }

    async fn read_antigravity(&self) -> ProbeResult {
        let login = match self.antigravity_login().await {
            Ok(l) => l,
            Err(early) => return early,
        };

        let ua = antigravity_user_agent(self.env.os_family);
        let load_url = format!("{}/v1internal:loadCodeAssist", self.env.antigravity_prod_url);
        let (status, assist_val) = match self
            .http
            .post_json(&load_url, &login.token, &ua, ANTIGRAVITY_LOAD_BODY)
            .await
        {
            Ok(resp) => resp,
            Err(_) => {
                return ProbeResult::error(None, "Antigravity plan lookup unreachable");
            }
        };

        if !(200..300).contains(&status) {
            return antigravity_failure(status, &assist_val, "Antigravity plan lookup", None);
        }

        let assist = assist_val.as_object();
        let plan = assist.and_then(antigravity_plan);
        let project = login.project.or_else(|| {
            assist
                .and_then(|a| a.get("cloudaicompanionProject"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });

        let payload = match project {
            None => "{}".to_string(),
            Some(ref proj) => json!({ "project": proj }).to_string(),
        };

        let mut summaries: Vec<Vec<Value>> = Vec::new();
        let mut failed: Option<(u16, Value)> = None;

        for base in [
            self.env.antigravity_daily_url.as_str(),
            self.env.antigravity_prod_url.as_str(),
        ] {
            let url = format!("{base}/v1internal:retrieveUserQuotaSummary");
            let Ok((q_status, q_val)) = self
                .http
                .post_json(&url, &login.token, &ua, &payload)
                .await
            else {
                continue;
            };
            if !(200..300).contains(&q_status) {
                if failed.is_none() {
                    failed = Some((q_status, q_val));
                }
                continue;
            }
            let Some(groups) = antigravity_groups(&q_val) else {
                continue;
            };
            let is_complete = antigravity_complete(&groups);
            summaries.push(groups);
            if is_complete {
                break;
            }
        }

        if summaries.is_empty() {
            return match failed {
                Some((f_status, f_val)) => {
                    antigravity_failure(f_status, &f_val, "Antigravity quota", plan)
                }
                None => ProbeResult::error(plan, "Antigravity quota unavailable"),
            };
        }

        ProbeResult::ok(plan, antigravity_limits(&summaries))
    }

    async fn antigravity_login(&self) -> Result<AntigravityLogin, ProbeResult> {
        if self.env.os_family != OsFamily::Darwin {
            let path = self.env.home_dir.join(".gemini").join("oauth_creds.json");
            let Ok(raw) = std::fs::read_to_string(path) else {
                return Err(ProbeResult::of("auth_needed"));
            };
            let Ok(creds) = serde_json::from_str::<Value>(&raw) else {
                return Err(ProbeResult::of("auth_needed"));
            };
            let token = creds
                .get("access_token")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let fresh = numeric_i64(creds.get("expiry_date"))
                .is_some_and(|ms| ms > Utc::now().timestamp_millis());
            return match (token, fresh) {
                (Some(tok), true) => Ok(AntigravityLogin {
                    token: tok.to_string(),
                    project: None,
                }),
                _ => Err(ProbeResult::of("auth_needed")),
            };
        }

        if let Some(stored) = self
            .read_keychain(ANTIGRAVITY_KEYCHAIN_SERVICE, Some("antigravity"))
            .await
        {
            if let Some(encoded) = stored.strip_prefix(ANTIGRAVITY_KEYRING_PREFIX) {
                if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(encoded) {
                    if let Ok(parsed) = serde_json::from_slice::<Value>(&decoded) {
                        if let Some(token_obj) = parsed.get("token").and_then(|v| v.as_object()) {
                            let access = token_obj
                                .get("access_token")
                                .and_then(|v| v.as_str())
                                .filter(|s| !s.is_empty());
                            let fresh = token_obj
                                .get("expiry")
                                .and_then(|v| v.as_str())
                                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                                .is_some_and(|dt| dt.timestamp() > Utc::now().timestamp() + 60);
                            if let (Some(tok), true) = (access, fresh) {
                                return Ok(AntigravityLogin {
                                    token: tok.to_string(),
                                    project: None,
                                });
                            }
                        }
                    }
                }
            }
        }

        let Some(acp_raw) = self
            .read_keychain(ANTIGRAVITY_KEYCHAIN_SERVICE, Some("antigravity-acp"))
            .await
        else {
            return Err(ProbeResult::of("auth_needed"));
        };
        let Ok(acp) = serde_json::from_str::<Value>(&acp_raw) else {
            return Err(ProbeResult::of("auth_needed"));
        };
        let Some(acp_obj) = acp.as_object() else {
            return Err(ProbeResult::of("auth_needed"));
        };

        let get_str = |key: &str| -> Result<&str, ProbeResult> {
            acp_obj
                .get(key)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| ProbeResult::of("auth_needed"))
        };
        let client_id = get_str("client_id")?;
        let client_secret = get_str("client_secret")?;
        let refresh_token = get_str("refresh_token")?;
        let token_uri = get_str("token_uri")?;

        let Ok(parsed_uri) = Url::parse(token_uri) else {
            return Err(ProbeResult::error(
                None,
                "Antigravity login names an unexpected token endpoint",
            ));
        };
        if parsed_uri.scheme() != "https" || parsed_uri.host_str() != Some(ANTIGRAVITY_TOKEN_HOST)
        {
            return Err(ProbeResult::error(
                None,
                "Antigravity login names an unexpected token endpoint",
            ));
        }

        let target_url = self
            .env
            .token_url_rewrite
            .as_deref()
            .unwrap_or(token_uri);
        let form = [
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ];
        let (status, resp) = self
            .http
            .post_form(target_url, &form)
            .await
            .map_err(|_| ProbeResult::error(None, "Google token endpoint unreachable"))?;

        if matches!(status, 400 | 401) {
            return Err(ProbeResult::of("auth_needed"));
        }
        let access = resp
            .get("access_token")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        if !(200..300).contains(&status) || access.is_none() {
            return Err(ProbeResult::error(
                None,
                format!("Google token endpoint answered HTTP {status}"),
            ));
        }
        let project = acp_obj
            .get("project_id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        Ok(AntigravityLogin {
            token: access.unwrap_or("").to_string(),
            project,
        })
    }

    async fn read_opencode(&self) -> ProbeResult {
        let Some(key) = self.opencode_api_key() else {
            return ProbeResult::of("no_plan");
        };
        let (status, body) = match self
            .http
            .get_json(&self.env.opencode_usage_url, Some(&key), &[])
            .await
        {
            Ok(resp) => resp,
            Err(_) => {
                return ProbeResult::error(None, "OpenCode usage endpoint unreachable");
            }
        };

        if status == 401 {
            return ProbeResult::of("auth_needed");
        }
        if matches!(status, 403 | 404) {
            return ProbeResult::of("no_plan");
        }
        if !(200..300).contains(&status) {
            return ProbeResult::error(None, format!("OpenCode usage endpoint answered HTTP {status}"));
        }
        let Some(usage) = body.get("usage").and_then(|v| v.as_object()) else {
            return ProbeResult::error(None, "OpenCode usage endpoint sent no usage");
        };

        let now_secs = Utc::now().timestamp();
        let mut limits = Vec::new();
        for (id, label, minutes) in [
            ("rolling", "Session", Some(300i64)),
            ("weekly", "Weekly", Some(10080i64)),
            ("monthly", "Monthly", None),
        ] {
            let Some(window) = usage.get(id).and_then(|v| v.as_object()) else {
                continue;
            };
            let Some(percent) = numeric_f64(window.get("percent")) else {
                continue;
            };
            let mut resets_at = format_iso_value(window.get("resetsAt"));
            if id == "rolling" && percent <= 0.0 {
                if let (Some(iso), Some(mins)) = (&resets_at, minutes) {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(iso) {
                        let diff = (dt.timestamp() - now_secs - mins * 60).abs();
                        if diff <= OPENCODE_PLACEHOLDER_TOLERANCE_SECS {
                            resets_at = None;
                        }
                    }
                }
            }
            limits.push(make_limit(label, percent, resets_at, minutes));
        }

        let plan = if limits.is_empty() {
            None
        } else {
            Some("Go".to_string())
        };
        ProbeResult::ok(plan, limits)
    }

    fn opencode_api_key(&self) -> Option<String> {
        let raw = std::fs::read_to_string(self.env.opencode_data_dir.join("auth.json")).ok()?;
        let auth = serde_json::from_str::<Value>(&raw).ok()?;
        let obj = auth.as_object()?;
        for entry in ["opencode-go", "opencode"] {
            let Some(login) = obj.get(entry).and_then(|v| v.as_object()) else {
                continue;
            };
            if login.get("type").and_then(|v| v.as_str()) == Some("api") {
                if let Some(key) = login
                    .get("key")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    return Some(key.to_string());
                }
            }
        }
        None
    }
}

struct ClaudeCreds {
    token: String,
    expires_at_ms: Option<i64>,
    plan: Option<String>,
}

enum CodexLogin {
    Token {
        token: String,
        account_id: Option<String>,
    },
    ApiKey,
    Missing,
}

struct AntigravityLogin {
    token: String,
    project: Option<String>,
}

fn codex_windows(
    rate_limit: Option<&Value>,
    session_label: &str,
    weekly_label: &str,
) -> Vec<UsageLimit> {
    let Some(rl) = rate_limit.and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    let slots = [
        rl.get("primary_window").and_then(|v| v.as_object()),
        rl.get("secondary_window").and_then(|v| v.as_object()),
    ];
    let meters = [
        (session_label, CODEX_SESSION_SECS),
        (weekly_label, CODEX_WEEK_SECS),
    ];
    let mut limits = Vec::new();
    let now_secs = Utc::now().timestamp();

    for (slot_idx, (label, secs)) in meters.into_iter().enumerate() {
        let mut chosen = slots
            .iter()
            .flatten()
            .copied()
            .find(|cand| numeric_i64(cand.get("limit_window_seconds")) == Some(secs));
        if chosen.is_none() {
            if let Some(slot_cand) = slots[slot_idx] {
                let dur = numeric_i64(slot_cand.get("limit_window_seconds"));
                if !matches!(dur, Some(CODEX_SESSION_SECS) | Some(CODEX_WEEK_SECS)) {
                    chosen = Some(slot_cand);
                }
            }
        }
        let Some(window) = chosen else {
            continue;
        };
        let Some(used_percent) = numeric_f64(window.get("used_percent")) else {
            continue;
        };
        let resets_at = if let Some(reset_at) = window.get("reset_at") {
            format_iso_value(Some(reset_at))
        } else if let Some(after) = numeric_i64(window.get("reset_after_seconds")) {
            format_unix_secs(now_secs + after)
        } else {
            None
        };
        let win_mins = numeric_i64(window.get("limit_window_seconds")).unwrap_or(secs) / 60;
        limits.push(make_limit(label, used_percent, resets_at, Some(win_mins)));
    }
    limits
}

fn codex_is_spark(entry: &Value) -> bool {
    let Some(obj) = entry.as_object() else {
        return false;
    };
    ["limit_name", "metered_feature"].iter().any(|k| {
        obj.get(*k)
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.to_ascii_lowercase().contains("spark"))
    })
}

fn antigravity_user_agent(os_family: OsFamily) -> String {
    let os = os_family.as_antigravity_os();
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    };
    format!("antigravity/hub/2.24.0 (aidev_client; os_type={os}; arch={arch})")
}

fn antigravity_failure(
    status: u16,
    body: &Value,
    what: &str,
    plan: Option<String>,
) -> ProbeResult {
    let subscription_required = status == 403
        && body
            .pointer("/error/details")
            .and_then(|v| v.as_array())
            .is_some_and(|details| {
                details.iter().any(|d| {
                    d.get("reason").and_then(|r| r.as_str()) == Some("SUBSCRIPTION_REQUIRED")
                })
            });
    if subscription_required {
        return ProbeResult::with_plan("no_plan", plan);
    }
    if matches!(status, 401 | 403) {
        return ProbeResult::with_plan("auth_needed", plan);
    }
    ProbeResult::error(plan, format!("{what} answered HTTP {status}"))
}

fn antigravity_plan(assist: &serde_json::Map<String, Value>) -> Option<String> {
    let paid = assist.get("paidTier").and_then(|v| v.as_object());
    if let Some(id) = paid.and_then(|p| p.get("id")).and_then(|v| v.as_str()) {
        match id {
            "g1-pro-tier" => return Some("Google AI Pro".to_string()),
            "g1-ultra-tier" => return Some("Google AI Ultra".to_string()),
            "g1-ultra-lite-tier" => return Some("Google AI Ultra Lite".to_string()),
            _ => {}
        }
    }
    let name = paid
        .and_then(|p| p.get("name"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            assist
                .get("currentTier")
                .and_then(|t| t.get("name"))
                .and_then(|v| v.as_str())
        })?;
    if name.trim().is_empty() {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    for tier in ["Ultra Lite", "Ultra", "Pro"] {
        if lower.contains(&tier.to_ascii_lowercase()) {
            return Some(format!("Google AI {tier}"));
        }
    }
    title_case(name)
}

fn antigravity_groups(body: &Value) -> Option<Vec<Value>> {
    let groups = body
        .pointer("/response/groups")
        .or_else(|| body.get("groups"))?
        .as_array()?;
    Some(groups.iter().filter(|g| g.is_object()).cloned().collect())
}

const ANTIGRAVITY_BUCKETS: [(&str, &str, i64); 4] = [
    ("gemini-5h", "Gemini", 300),
    ("gemini-weekly", "Gemini Weekly", 10080),
    ("3p-5h", "Claude", 300),
    ("3p-weekly", "Claude Weekly", 10080),
];

fn antigravity_shared_buckets(groups: &[Value]) -> Vec<&serde_json::Map<String, Value>> {
    let mut out = Vec::new();
    for group in groups {
        if group.get("displayName").and_then(|v| v.as_str()) == Some(ANTIGRAVITY_ARGON_GROUP) {
            continue;
        }
        if let Some(buckets) = group.get("buckets").and_then(|v| v.as_array()) {
            for b in buckets {
                if let Some(obj) = b.as_object() {
                    out.push(obj);
                }
            }
        }
    }
    out
}

fn antigravity_complete(groups: &[Value]) -> bool {
    let usable: HashSet<&str> = antigravity_shared_buckets(groups)
        .into_iter()
        .filter_map(|b| {
            let id = b.get("bucketId").and_then(|v| v.as_str())?;
            numeric_f64(b.get("remainingFraction")).map(|_| id)
        })
        .collect();
    ANTIGRAVITY_BUCKETS
        .iter()
        .all(|(id, _, _)| usable.contains(id))
}

fn antigravity_limits(summaries: &[Vec<Value>]) -> Vec<UsageLimit> {
    let mut pooled: HashMap<&str, &serde_json::Map<String, Value>> = HashMap::new();
    for groups in summaries {
        for bucket in antigravity_shared_buckets(groups) {
            let Some(id) = bucket.get("bucketId").and_then(|v| v.as_str()) else {
                continue;
            };
            if ANTIGRAVITY_BUCKETS.iter().any(|(k, _, _)| *k == id)
                && !pooled.contains_key(id)
                && numeric_f64(bucket.get("remainingFraction")).is_some()
            {
                pooled.insert(id, bucket);
            }
        }
    }

    let mut argon = summaries.iter().find_map(|g| antigravity_argon(g));
    let mut limits = Vec::new();

    for (id, label, minutes) in ANTIGRAVITY_BUCKETS {
        if id.starts_with("3p-") {
            if let Some(a) = argon.take() {
                limits.push(a);
            }
        }
        if let Some(bucket) = pooled.get(id) {
            limits.push(antigravity_bucket_limit(label, bucket, minutes));
        }
    }
    if let Some(a) = argon {
        limits.push(a);
    }
    limits
}

fn antigravity_argon(groups: &[Value]) -> Option<UsageLimit> {
    let mut weekly_buckets = Vec::new();
    for group in groups {
        if group.get("displayName").and_then(|v| v.as_str()) == Some(ANTIGRAVITY_ARGON_GROUP) {
            if let Some(buckets) = group.get("buckets").and_then(|v| v.as_array()) {
                for b in buckets {
                    if let Some(obj) = b.as_object() {
                        if obj.get("window").and_then(|v| v.as_str()) == Some("weekly") {
                            weekly_buckets.push(obj);
                        }
                    }
                }
            }
        }
    }
    if weekly_buckets.len() != 1 {
        return None;
    }
    let bucket = weekly_buckets[0];
    let id = bucket
        .get("bucketId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?;
    if ANTIGRAVITY_BUCKETS.iter().any(|(k, _, _)| *k == id) {
        return None;
    }
    if bucket.get("disabled").and_then(|v| v.as_bool()) == Some(true) {
        return None;
    }
    numeric_f64(bucket.get("remainingFraction"))?;
    Some(antigravity_bucket_limit("Argon Weekly", bucket, 10080))
}

fn antigravity_bucket_limit(
    label: &str,
    bucket: &serde_json::Map<String, Value>,
    minutes: i64,
) -> UsageLimit {
    let remaining = numeric_f64(bucket.get("remainingFraction"))
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let used = (1.0 - remaining) * 100.0;
    let resets_at = format_iso_value(bucket.get("resetTime"));
    make_limit(label, used, resets_at, Some(minutes))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::battery::CmdOutput;
    use axum::{
        extract::State,
        http::{HeaderMap, StatusCode},
        routing::{get, post},
        Json, Router,
    };
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::TempDir;

    #[derive(Debug, Default)]
    struct MockRunner {
        items: std::sync::Mutex<HashMap<(String, Option<String>), String>>,
        seen_accounts: std::sync::Mutex<Vec<Option<String>>>,
    }

    impl MockRunner {
        fn set_keychain(&self, service: &str, account: Option<&str>, secret: &str) {
            self.items.lock().unwrap().insert(
                (service.to_string(), account.map(str::to_string)),
                secret.to_string(),
            );
        }

        fn ran_count(&self) -> usize {
            self.seen_accounts.lock().unwrap().len()
        }
    }

    impl CommandRunner for MockRunner {
        fn run<'a>(
            &'a self,
            program: &'a str,
            args: &'a [&'a str],
            _timeout: Duration,
        ) -> BoxFuture<'a, Result<CmdOutput, String>> {
            let mut service = String::new();
            let mut account: Option<String> = None;
            let mut i = 0;
            while i < args.len() {
                if args[i] == "-s" && i + 1 < args.len() {
                    service = args[i + 1].to_string();
                    i += 2;
                } else if args[i] == "-a" && i + 1 < args.len() {
                    account = Some(args[i + 1].to_string());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            self.seen_accounts.lock().unwrap().push(account.clone());
            let found = {
                let map = self.items.lock().unwrap();
                map.get(&(service.clone(), account)).cloned().or_else(|| {
                    map.iter()
                        .find(|((s, _), _)| s == &service)
                        .map(|(_, v)| v.clone())
                })
            };
            let _ = program;
            Box::pin(async move {
                Ok(match found {
                    Some(secret) => CmdOutput {
                        success: true,
                        stdout: secret,
                        stderr: String::new(),
                    },
                    None => CmdOutput {
                        success: false,
                        stdout: String::new(),
                        stderr: "not found".to_string(),
                    },
                })
            })
        }
    }

    #[derive(Debug, Clone)]
    struct RecordedReq {
        path: String,
        auth: Option<String>,
        user_agent: Option<String>,
        anthropic_beta: Option<String>,
        account_id: Option<String>,
        body: String,
    }

    #[derive(Default)]
    struct MockHttpState {
        queues: std::sync::Mutex<HashMap<String, VecDeque<(u16, Value)>>>,
        recorded: std::sync::Mutex<Vec<RecordedReq>>,
        hits: AtomicUsize,
    }

    impl MockHttpState {
        fn push(&self, path: &str, status: u16, body: Value) {
            self.queues
                .lock()
                .unwrap()
                .entry(path.to_string())
                .or_default()
                .push_back((status, body));
        }

        fn requests(&self) -> Vec<RecordedReq> {
            self.recorded.lock().unwrap().clone()
        }

        fn hit_count(&self) -> usize {
            self.hits.load(Ordering::SeqCst)
        }
    }

    async fn mock_handler(
        State(state): State<Arc<MockHttpState>>,
        uri: axum::http::Uri,
        headers: HeaderMap,
        body: String,
    ) -> (StatusCode, Json<Value>) {
        let path = uri.path().to_string();
        state.hits.fetch_add(1, Ordering::SeqCst);
        let h = |name: &str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        state.recorded.lock().unwrap().push(RecordedReq {
            path: path.clone(),
            auth: h("authorization"),
            user_agent: h("user-agent"),
            anthropic_beta: h("anthropic-beta"),
            account_id: h("chatgpt-account-id"),
            body,
        });

        let next = state
            .queues
            .lock()
            .unwrap()
            .get_mut(&path)
            .and_then(|q| q.pop_front())
            .unwrap_or((500, json!({"error": "unexpected request"})));
        (
            StatusCode::from_u16(next.0).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(next.1),
        )
    }

    async fn start_mock_server() -> (String, Arc<MockHttpState>) {
        let state = Arc::new(MockHttpState::default());
        let app = Router::new()
            .route("/claude/usage", get(mock_handler))
            .route("/codex/usage", get(mock_handler))
            .route("/opencode/usage", get(mock_handler))
            .route("/token", post(mock_handler))
            .route("/prod/v1internal:loadCodeAssist", post(mock_handler))
            .route(
                "/daily/v1internal:retrieveUserQuotaSummary",
                post(mock_handler),
            )
            .route(
                "/prod/v1internal:retrieveUserQuotaSummary",
                post(mock_handler),
            )
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (format!("http://{addr}"), state)
    }

    fn setup_env(root: &Path, base_url: &str, os_family: OsFamily) -> UsageEnvironment {
        let bin = root.join("bin");
        let home = root.join("home");
        let claude = root.join("claude");
        let codex_a = root.join("codex-a");
        let opencode = root.join("opencode");
        for d in [&bin, &home, &claude, &codex_a, &opencode] {
            std::fs::create_dir_all(d).unwrap();
        }
        UsageEnvironment {
            os_family,
            home_dir: home,
            claude_dirs: vec![claude],
            codex_homes: vec![codex_a],
            opencode_data_dir: opencode,
            path_dirs: vec![bin],
            current_user: Some("tester".to_string()),
            claude_usage_url: format!("{base_url}/claude/usage"),
            codex_usage_url: format!("{base_url}/codex/usage"),
            antigravity_prod_url: format!("{base_url}/prod"),
            antigravity_daily_url: format!("{base_url}/daily"),
            opencode_usage_url: format!("{base_url}/opencode/usage"),
            token_url_rewrite: Some(format!("{base_url}/token")),
        }
    }

    fn install_bin(env: &UsageEnvironment, name: &str) {
        std::fs::write(env.path_dirs[0].join(name), "#!/bin/sh\n").unwrap();
    }

    fn write_json(path: &Path, value: Value) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, serde_json::to_string(&value).unwrap()).unwrap();
    }

    fn find_provider<'a>(snap: &'a AiUsageSnapshot, id: &str) -> &'a ProviderUsage {
        snap.providers.iter().find(|p| p.id == id).unwrap()
    }

    fn sel(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[tokio::test]
    async fn claude_reads_keychain_and_never_refreshes_expired() {
        let tmp = TempDir::new().unwrap();
        let (base_url, http) = start_mock_server().await;
        let env = setup_env(tmp.path(), &base_url, OsFamily::Darwin);
        install_bin(&env, "claude");
        let runner = Arc::new(MockRunner::default());

        let token = "claude-secret-token";
        let future_ms = (Utc::now().timestamp() + 3600) * 1000;
        runner.set_keychain(
            CLAUDE_KEYCHAIN_SERVICE,
            Some("tester"),
            &json!({
                "claudeAiOauth": {
                    "accessToken": token,
                    "refreshToken": "do-not-refresh",
                    "expiresAt": future_ms,
                    "subscriptionType": "max"
                }
            })
            .to_string(),
        );
        http.push(
            "/claude/usage",
            200,
            json!({
                "five_hour": {"utilization": 22.4, "resets_at": "2026-12-01T15:00:00Z"},
                "seven_day": {"utilization": 51.0, "resets_at": "2026-12-07T00:00:00Z"},
                "seven_day_sonnet": {"utilization": 10.0}
            }),
        );

        let agg = UsageAggregator::new(env.clone(), runner.clone());
        let selected = sel(&["claude"]);
        let snap = agg.snapshot(Some(&selected), false).await;
        let serialized = serde_json::to_string(&snap).unwrap();
        assert!(!serialized.contains(token));
        assert!(!serialized.contains("do-not-refresh"));

        let claude = find_provider(&snap, "claude");
        assert_eq!(claude.status, "ok");
        assert_eq!(claude.plan.as_deref(), Some("Max"));
        assert_eq!(claude.limits.len(), 3);
        assert_eq!(claude.limits[0].id, "session");
        assert_eq!(claude.limits[0].used_percent, 22.4);
        assert_eq!(claude.limits[0].window_minutes, Some(300));

        let reqs = http.requests();
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].anthropic_beta.as_deref(), Some("oauth-2025-04-20"));
        assert_eq!(reqs[0].auth.as_deref(), Some("Bearer claude-secret-token"));

        // Expired token returns auth_needed without calling HTTP
        let past_ms = (Utc::now().timestamp() - 60) * 1000;
        runner.set_keychain(
            CLAUDE_KEYCHAIN_SERVICE,
            Some("tester"),
            &json!({
                "claudeAiOauth": {
                    "accessToken": token,
                    "expiresAt": past_ms,
                    "subscriptionType": "pro"
                }
            })
            .to_string(),
        );
        let expired = agg.snapshot(Some(&selected), true).await;
        let claude_exp = find_provider(&expired, "claude");
        assert_eq!(claude_exp.status, "auth_needed");
        assert_eq!(claude_exp.plan.as_deref(), Some("Pro"));
        assert_eq!(http.hit_count(), 1);
    }

    #[tokio::test]
    async fn codex_reads_tokens_spark_and_api_key_no_plan() {
        let tmp = TempDir::new().unwrap();
        let (base_url, http) = start_mock_server().await;
        let env = setup_env(tmp.path(), &base_url, OsFamily::Linux);
        let auth_path = env.codex_homes[0].join("auth.json");
        write_json(
            &auth_path,
            json!({"tokens": {"access_token": "codex-tok", "account_id": "acct-99", "refresh_token": "no-touch"}}),
        );
        http.push(
            "/codex/usage",
            200,
            json!({
                "plan_type": "self_serve_business",
                "rate_limit": {
                    "primary_window": {"used_percent": 7.0, "limit_window_seconds": 604800, "reset_at": 1796601600}
                },
                "additional_rate_limits": [
                    {
                        "limit_name": "GPT-Codex-Spark",
                        "rate_limit": {
                            "primary_window": {"used_percent": 15.5, "limit_window_seconds": 18000, "reset_after_seconds": 600}
                        }
                    }
                ]
            }),
        );

        let agg = UsageAggregator::new(env.clone(), Arc::new(MockRunner::default()));
        let selected = sel(&["codex"]);
        let snap = agg.snapshot(Some(&selected), false).await;
        let codex = find_provider(&snap, "codex");
        assert!(codex.installed);
        assert_eq!(codex.status, "ok");
        assert_eq!(codex.plan.as_deref(), Some("Self Serve Business"));
        assert_eq!(codex.limits.len(), 2);
        assert_eq!(codex.limits[0].id, "weekly");
        assert_eq!(codex.limits[0].window_minutes, Some(10080));
        assert_eq!(codex.limits[1].id, "spark");
        assert_eq!(codex.limits[1].window_minutes, Some(300));
        assert_eq!(http.requests()[0].account_id.as_deref(), Some("acct-99"));

        // API key only -> no_plan, no HTTP request
        write_json(&auth_path, json!({"OPENAI_API_KEY": "sk-test"}));
        let api_snap = agg.snapshot(Some(&selected), true).await;
        assert_eq!(find_provider(&api_snap, "codex").status, "no_plan");
        assert_eq!(http.hit_count(), 1);
    }

    #[tokio::test]
    async fn antigravity_mint_merge_argon_and_endpoint_validation() {
        let tmp = TempDir::new().unwrap();
        let (base_url, http) = start_mock_server().await;
        let env = setup_env(tmp.path(), &base_url, OsFamily::Darwin);
        install_bin(&env, "agy");
        let runner = Arc::new(MockRunner::default());

        // Stored CLI token expires within 60s -> mints from ACP login
        let soon = (Utc::now() + chrono::Duration::seconds(20))
            .to_rfc3339_opts(SecondsFormat::Secs, true);
        let b64 = base64::engine::general_purpose::STANDARD.encode(
            json!({"token": {"access_token": "stale-cli", "expiry": soon}}).to_string(),
        );
        runner.set_keychain(
            ANTIGRAVITY_KEYCHAIN_SERVICE,
            Some("antigravity"),
            &format!("{ANTIGRAVITY_KEYRING_PREFIX}{b64}"),
        );
        runner.set_keychain(
            ANTIGRAVITY_KEYCHAIN_SERVICE,
            Some("antigravity-acp"),
            &json!({
                "client_id": "fake-id",
                "client_secret": "fake-secret",
                "refresh_token": "fake-refresh",
                "token_uri": "https://oauth2.googleapis.com/token",
                "project_id": "proj-acp"
            })
            .to_string(),
        );

        http.push("/token", 200, json!({"access_token": "minted-tok", "expires_in": 3599}));
        http.push(
            "/prod/v1internal:loadCodeAssist",
            200,
            json!({"paidTier": {"id": "g1-new-tier", "name": "AI Ultra for Business"}, "cloudaicompanionProject": "proj-assist"}),
        );
        http.push(
            "/daily/v1internal:retrieveUserQuotaSummary",
            200,
            json!({
                "response": {
                    "groups": [
                        {"displayName": "Gemini", "buckets": [{"bucketId": "gemini-5h", "remainingFraction": 0.5}]},
                        {"displayName": "Gemini 4 Argon", "buckets": [
                            {"bucketId": "argon-weekly", "window": "weekly", "disabled": false, "remainingFraction": 0.8, "resetTime": "2026-12-07T00:00:00Z"},
                            {"bucketId": "argon-5h", "window": "5h", "remainingFraction": 0.1}
                        ]}
                    ]
                }
            }),
        );
        http.push(
            "/prod/v1internal:retrieveUserQuotaSummary",
            200,
            json!({
                "groups": [
                    {"displayName": "Gemini", "buckets": [
                        {"bucketId": "gemini-5h", "remainingFraction": 0.1},
                        {"bucketId": "gemini-weekly", "remainingFraction": 0.6}
                    ]},
                    {"displayName": "Third party", "buckets": [
                        {"bucketId": "3p-5h", "remainingFraction": 0.95},
                        {"bucketId": "3p-weekly", "remainingFraction": 0.7}
                    ]}
                ]
            }),
        );

        let agg = UsageAggregator::new(env.clone(), runner.clone());
        let selected = sel(&["antigravity"]);
        let snap = agg.snapshot(Some(&selected), false).await;
        let json_str = serde_json::to_string(&snap).unwrap();
        for secret in ["stale-cli", "minted-tok", "fake-refresh", "fake-secret"] {
            assert!(!json_str.contains(secret));
        }

        let agy = find_provider(&snap, "antigravity");
        assert_eq!(agy.status, "ok");
        assert_eq!(agy.plan.as_deref(), Some("Google AI Ultra"));
        let summary: Vec<(&str, f64)> = agy
            .limits
            .iter()
            .map(|l| (l.label.as_str(), l.used_percent))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("Gemini", 50.0),
                ("Gemini Weekly", 40.0),
                ("Argon Weekly", 20.0),
                ("Claude", 5.0),
                ("Claude Weekly", 30.0),
            ]
        );
        assert_eq!(
            agy.limits[2].resets_at.as_deref(),
            Some("2026-12-07T00:00:00Z")
        );
        let prod_req = http
            .requests()
            .into_iter()
            .find(|r| r.path == "/prod/v1internal:retrieveUserQuotaSummary")
            .unwrap();
        assert_eq!(prod_req.body, r#"{"project":"proj-acp"}"#);
        assert!(prod_req
            .user_agent
            .as_deref()
            .is_some_and(|ua| ua.starts_with("antigravity/hub/2.24.0 (aidev_client; os_type=darwin;")));

        // Non-Google token_uri must be rejected before making any HTTP call
        let prev_hits = http.hit_count();
        for bad_uri in [
            "https://evil.example.com/token",
            "http://oauth2.googleapis.com/token",
            "https://oauth2.googleapis.com.evil.test/token",
        ] {
            runner.set_keychain(
                ANTIGRAVITY_KEYCHAIN_SERVICE,
                Some("antigravity-acp"),
                &json!({
                    "client_id": "fake-id",
                    "client_secret": "fake-secret",
                    "refresh_token": "fake-refresh",
                    "token_uri": bad_uri
                })
                .to_string(),
            );
            let bad = agg.snapshot(Some(&selected), true).await;
            let agy_bad = find_provider(&bad, "antigravity");
            assert_eq!(agy_bad.status, "error");
            assert_eq!(
                agy_bad.error.as_deref(),
                Some("Antigravity login names an unexpected token endpoint")
            );
        }
        assert_eq!(http.hit_count(), prev_hits);
    }

    #[tokio::test]
    async fn opencode_status_disabled_default_and_cache() {
        let tmp = TempDir::new().unwrap();
        let (base_url, http) = start_mock_server().await;
        let env = setup_env(tmp.path(), &base_url, OsFamily::Linux);
        install_bin(&env, "opencode");

        let auth = env.opencode_data_dir.join("auth.json");
        write_json(&auth, json!({"opencode-go": {"type": "api", "key": "oc-key-123"}}));
        let placeholder = (Utc::now() + chrono::Duration::seconds(300 * 60 + 1))
            .to_rfc3339_opts(SecondsFormat::Secs, true);
        http.push(
            "/opencode/usage",
            200,
            json!({
                "usage": {
                    "rolling": {"percent": 0, "resetsAt": placeholder},
                    "weekly": {"percent": 33.33, "resetsAt": "2026-12-07T00:00:00.000Z"},
                    "monthly": {"percent": 120, "resetsAt": "2027-01-01T00:00:00Z"}
                }
            }),
        );
        http.push("/opencode/usage", 502, json!({"err": "boom"}));

        let runner = Arc::new(MockRunner::default());
        let agg = UsageAggregator::new(env.clone(), runner.clone());

        // Without selected list, only installed providers (opencode) are enabled
        let snap = agg.snapshot(None, false).await;
        assert_eq!(
            snap.providers.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["claude", "codex", "antigravity", "opencode"]
        );
        assert_eq!(
            snap.providers.iter().map(|p| p.enabled).collect::<Vec<_>>(),
            vec![false, false, false, true]
        );
        let oc = find_provider(&snap, "opencode");
        assert_eq!(oc.status, "ok");
        assert_eq!(oc.plan.as_deref(), Some("Go"));
        assert_eq!(oc.limits[0].resets_at, None);
        assert_eq!(oc.limits[1].used_percent, 33.3);
        assert_eq!(oc.limits[2].used_percent, 100.0);
        assert!(!serde_json::to_string(&snap).unwrap().contains("oc-key-123"));
        assert_eq!(runner.ran_count(), 0);

        // Cached hit skips HTTP
        let cached = agg.snapshot(None, false).await;
        assert_eq!(cached, snap);
        assert_eq!(http.hit_count(), 1);

        // Refresh hits HTTP again
        let refreshed = agg.snapshot(None, true).await;
        let oc_err = find_provider(&refreshed, "opencode");
        assert_eq!(oc_err.status, "error");
        assert_eq!(
            oc_err.error.as_deref(),
            Some("OpenCode usage endpoint answered HTTP 502")
        );

        // Explicitly selecting an uninstalled provider yields not_installed without probing
        let selected = sel(&["claude"]);
        let not_inst = agg.snapshot(Some(&selected), false).await;
        assert_eq!(find_provider(&not_inst, "claude").status, "not_installed");
        assert_eq!(find_provider(&not_inst, "opencode").status, "disabled");
        assert_eq!(http.hit_count(), 2);
    }
}
