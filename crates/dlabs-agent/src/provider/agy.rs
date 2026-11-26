//! Antigravity CLI driver over ACP. Facts behind each choice: docs/20-research/20261126-agy-cli-spike.md (upstream).

use super::acp::{AcpConnection, AcpError, AcpHandler};
use super::{Cap, ProviderDriver, ProviderSession, ProviderTurn, SessionSpec, TurnCode, TurnError, WriteGuard, binaries, policy};
use crate::types::{ModelInfo, TokenUsage};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const APP_DATA_DIR: &str = "agy-dlabsos";
pub const LEVELS: [&str; 4] = ["low", "medium", "high", "xhigh"];
const AUTH_MARKERS: [&str; 3] = ["authentication required", "authentication failed", "not logged in"];

/// In this app data dir only; the spike saw strict ask for writes, commands and reads.
pub fn settings() -> Value {
    json!({"toolPermission": "strict"})
}

/// agy runs its own slash commands (/goal, /swarm, /schedule), which act outside this chat's policy; a path like /Users/x is not one.
pub fn is_slash_command(text: &str) -> bool {
    let Some(rest) = text.trim_start().strip_prefix('/') else { return false };
    let mut chars = rest.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for c in chars {
        if c.is_whitespace() {
            return true;
        }
        if !(c.is_alphanumeric() || c == '_' || c == '-') {
            return false;
        }
    }
    true
}

/// `gemini-3.8-flash-medium` → family `gemini-3.8-flash`, level `medium`; an explicit effort wins.
pub fn split_model(model: Option<&str>, effort: Option<&str>) -> (Option<String>, Option<String>) {
    let effort = effort.filter(|e| LEVELS.contains(e)).map(str::to_string);
    let Some(model) = model.filter(|m| !m.is_empty()) else { return (None, effort) };
    let split = model.rsplit_once('-').filter(|(family, level)| !family.is_empty() && LEVELS.contains(level));
    match split {
        Some((family, level)) => (Some(family.to_string()), effort.or_else(|| Some(level.to_string()))),
        None => (Some(model.to_string()), effort),
    }
}

fn id_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Turn state the ACP reader feeds: reply chunks and the permission answers given.
struct TurnState {
    tools: Option<Vec<String>>,
    mcp_servers: Vec<String>,
    write_guard: Option<WriteGuard>,
    collect: AtomicBool,
    chunks: Mutex<Vec<String>>,
    denied: Mutex<Vec<String>>,
    approved: Mutex<HashSet<String>>,
    unapproved: Mutex<Vec<String>>,
}

impl TurnState {
    fn reset(&self) {
        for list in [&self.chunks, &self.denied, &self.unapproved] {
            if let Ok(mut l) = list.lock() {
                l.clear();
            }
        }
    }
}

#[async_trait]
impl AcpHandler for TurnState {
    fn on_notification(&self, method: &str, params: &Value) {
        if method != "session/update" || !self.collect.load(Ordering::SeqCst) {
            return;
        }
        let update = params.get("update").cloned().unwrap_or(Value::Null);
        match update.get("sessionUpdate").and_then(Value::as_str) {
            Some("agent_message_chunk") => {
                let content = update.get("content");
                if content.and_then(|c| c.get("type")).and_then(Value::as_str) == Some("text") {
                    let text = content.and_then(|c| c.get("text")).and_then(Value::as_str).unwrap_or("");
                    if let Ok(mut chunks) = self.chunks.lock() {
                        chunks.push(text.to_string());
                    }
                }
            }
            Some("tool_call" | "tool_call_update") if update.get("status").and_then(Value::as_str) == Some("completed") => {
                let name = update.get("name").and_then(Value::as_str).unwrap_or("");
                let approved = self.approved.lock().is_ok_and(|a| a.contains(&id_str(update.get("toolCallId"))));
                // a tool that finished without our consent means agy bypassed the permission callback
                if !policy::is_internal(name) && !approved
                    && let Ok(mut u) = self.unapproved.lock()
                {
                    u.push(if name.is_empty() { "unknown tool".to_string() } else { name.to_string() });
                }
            }
            _ => {}
        }
    }

    async fn on_request(&self, method: &str, params: &Value) -> Result<Value, String> {
        if method != "session/request_permission" {
            return Err(format!("{method} is not offered by this client"));
        }
        let call = params.get("toolCall").cloned().unwrap_or(Value::Null);
        let name = call.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        let kind = call.get("kind").and_then(Value::as_str);
        let servers: Vec<&str> = self.mcp_servers.iter().map(String::as_str).collect();
        let mut allowed = policy::allows(self.tools.as_deref(), &servers, &name);
        if allowed && policy::is_write(&name, kind)
            && let Some(guard) = &self.write_guard
        {
            allowed = guard().await;
        }
        if allowed {
            if let Ok(mut a) = self.approved.lock() {
                a.insert(id_str(call.get("toolCallId")));
            }
        } else if let Ok(mut d) = self.denied.lock() {
            d.push(if name.is_empty() { kind.unwrap_or("").to_string() } else { name });
        }
        let wanted = if allowed { "allow_once" } else { "reject_once" };
        let option = params
            .get("options")
            .and_then(Value::as_array)
            .and_then(|opts| opts.iter().find(|o| o.get("kind").and_then(Value::as_str) == Some(wanted)));
        Ok(match option.and_then(|o| o.get("optionId")) {
            Some(id) => json!({"outcome": {"outcome": "selected", "optionId": id}}),
            None => json!({"outcome": {"outcome": "cancelled"}}),
        })
    }
}

impl std::fmt::Debug for AgySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgySession").field("spec", &self.spec).field("conn", &self.conn).finish_non_exhaustive()
    }
}

pub struct AgySession {
    driver: AgyDriver,
    spec: SessionSpec,
    conn: AcpConnection,
    state: Arc<TurnState>,
    session_id: Mutex<Option<String>>,
}

impl AgySession {
    fn new(driver: AgyDriver, spec: SessionSpec) -> Self {
        let state = Arc::new(TurnState {
            tools: spec.tools.clone(),
            mcp_servers: spec.mcp_servers.keys().cloned().collect(),
            write_guard: spec.write_guard.clone(),
            collect: AtomicBool::new(false),
            chunks: Mutex::default(),
            denied: Mutex::default(),
            approved: Mutex::default(),
            unapproved: Mutex::default(),
        });
        Self { driver, spec, conn: AcpConnection::new(), state, session_id: Mutex::new(None) }
    }

    fn session_id(&self) -> Option<String> {
        self.session_id.lock().ok().and_then(|s| s.clone())
    }

    async fn start(&self) -> Result<(), TurnError> {
        let result = self.handshake().await;
        if let Err(e) = result {
            self.conn.close().await;
            return Err(self.error(&e));
        }
        Ok(())
    }

    async fn handshake(&self) -> Result<(), AcpError> {
        let binary = self.driver.binary().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "agy".into());
        let argv = vec![binary, "acp".into(), "--app-data-dir".into(), self.driver.app_data_dir.clone(), "--disable-telemetry".into()];
        let mut env = self.driver.env.clone();
        env.extend(self.spec.env.clone());
        let handler: Arc<dyn AcpHandler> = self.state.clone();
        self.conn.start(&argv, &self.spec.cwd, &env, handler).await?;
        let minute = Some(Duration::from_secs(60));
        self.conn
            .request(
                "initialize",
                json!({"protocolVersion": 1, "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false}}),
                minute,
            )
            .await?;
        let servers: Vec<Value> = self
            .spec
            .mcp_servers
            .iter()
            .map(|(name, s)| {
                let headers: Vec<Value> = s.headers.iter().map(|(k, v)| json!({"name": k, "value": v})).collect();
                json!({"type": "http", "name": name, "url": s.url, "headers": headers})
            })
            .collect();
        let cwd = self.spec.cwd.to_string_lossy().into_owned();
        let mut session_id = None;
        if let Some(handle) = &self.spec.resume_handle {
            match self
                .conn
                .request("session/load", json!({"sessionId": handle, "cwd": cwd, "mcpServers": servers}), Some(Duration::from_secs(120)))
                .await
            {
                Ok(_) => session_id = Some(handle.clone()),
                Err(AcpError::Timeout) => return Err(AcpError::Timeout),
                Err(_) => {}
            }
        }
        let session_id = match session_id {
            Some(id) => id,
            None => {
                let mut params = json!({"cwd": cwd, "mcpServers": servers});
                if let Some(prompt) = self.spec.system_prompt.as_deref().filter(|p| !p.is_empty()) {
                    params["_meta"] = json!({"antigravity": {"systemPrompt": {"append": prompt}}});
                }
                let result = self.conn.request("session/new", params, Some(Duration::from_secs(120))).await?;
                match result.get("sessionId") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) if !other.is_null() => other.to_string(),
                    _ => return Err(AcpError::rpc("session/new returned no sessionId")),
                }
            }
        };
        if let Ok(mut s) = self.session_id.lock() {
            *s = Some(session_id.clone());
        }
        let (family, level) = split_model(self.spec.model.as_deref(), self.spec.effort.as_deref());
        if let Some(family) = family {
            self.conn
                .request("session/set_config_option", json!({"sessionId": session_id, "configId": "model", "value": family}), minute)
                .await?;
        }
        if let Some(level) = level {
            self.conn
                .request("session/set_config_option", json!({"sessionId": session_id, "configId": "thought_level", "value": level}), minute)
                .await?;
        }
        Ok(())
    }

    fn error(&self, exc: &AcpError) -> TurnError {
        let text = format!("{exc} {}", self.conn.stderr_tail()).to_lowercase();
        if AUTH_MARKERS.iter().any(|m| text.contains(m)) {
            return TurnError::new(TurnCode::Auth, "Antigravity is not logged in on this machine. Run `agy` once in a terminal and sign in.");
        }
        if *exc == AcpError::Timeout {
            return TurnError::new(TurnCode::Timeout, "Antigravity did not answer in time.");
        }
        TurnError::new(TurnCode::Cli, format!("Antigravity failed: {exc}"))
    }
}

#[async_trait]
impl ProviderSession for AgySession {
    fn resume_handle(&self) -> Option<String> {
        self.session_id().or_else(|| self.spec.resume_handle.clone())
    }

    async fn run_turn(&self, text: &str) -> Result<ProviderTurn, TurnError> {
        if !self.conn.alive() {
            return Err(TurnError::new(TurnCode::Cli, "Antigravity session is closed."));
        }
        if is_slash_command(text) {
            return Err(TurnError::new(TurnCode::CapabilityMissing, "Slash commands are not available with Antigravity in this chat."));
        }
        if !self.driver.settings_ok() {
            return Err(TurnError::new(
                TurnCode::Cli,
                format!("Antigravity's settings in ~/.gemini/{} were changed; reopen the chat.", self.driver.app_data_dir),
            ));
        }
        self.state.reset();
        self.state.collect.store(true, Ordering::SeqCst);
        let result = self
            .conn
            .request(
                "session/prompt",
                json!({"sessionId": self.session_id(), "prompt": [{"type": "text", "text": text}]}),
                self.driver.turn_timeout,
            )
            .await;
        self.state.collect.store(false, Ordering::SeqCst);
        let result = result.map_err(|e| self.error(&e))?;

        let mut unapproved = self.state.unapproved.lock().map(|u| u.clone()).unwrap_or_default();
        if !unapproved.is_empty() {
            unapproved.sort();
            unapproved.dedup();
            return Err(TurnError::new(
                TurnCode::Cli,
                format!("Antigravity ran {} without asking; the session was stopped.", unapproved.join(", ")),
            ));
        }
        if result.get("stopReason").and_then(Value::as_str) == Some("cancelled") {
            return Err(TurnError::new(TurnCode::Cancelled, "The turn was cancelled."));
        }
        let mut reply = self.state.chunks.lock().map(|c| c.concat()).unwrap_or_default();
        let mut denied = self.state.denied.lock().map(|d| d.clone()).unwrap_or_default();
        if reply.trim().is_empty() && !denied.is_empty() {
            // agy often stops silently after a refused tool; say what was blocked instead of an empty answer
            denied.sort();
            denied.dedup();
            reply = format!("I could not finish this: this chat is not allowed to use {}.", denied.join(", "));
        }
        let usage = result.get("usage").cloned().unwrap_or(Value::Null);
        let tokens = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
        Ok(ProviderTurn {
            reply,
            resume_handle: self.session_id(),
            usage: TokenUsage { input_tokens: tokens("inputTokens"), output_tokens: tokens("outputTokens") },
            cost_usd: 0.0,
            cost_known: false,
        })
    }

    async fn interrupt(&self) {
        if let Some(id) = self.session_id()
            && self.conn.alive()
        {
            let _ = self.conn.notify("session/cancel", json!({"sessionId": id})).await;
        }
    }

    async fn close(&self) {
        self.conn.close().await;
    }
}

#[derive(Debug, Clone)]
pub struct AgyDriver {
    pub app_data_dir: String,
    pub turn_timeout: Option<Duration>,
    pub gemini_dir: PathBuf,
    binary: Option<PathBuf>,
    env: BTreeMap<String, String>,
}

impl Default for AgyDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl AgyDriver {
    pub fn new() -> Self {
        Self {
            app_data_dir: APP_DATA_DIR.to_string(),
            turn_timeout: Some(Duration::from_secs(600)),
            gemini_dir: binaries::home_dir().join(".gemini"),
            binary: None,
            env: BTreeMap::new(),
        }
    }

    /// A fixed CLI path instead of discovery.
    pub fn with_binary(mut self, path: impl Into<PathBuf>) -> Self {
        self.binary = Some(path.into());
        self
    }

    pub fn with_gemini_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.gemini_dir = dir.into();
        self
    }

    pub fn with_turn_timeout(mut self, timeout: Option<Duration>) -> Self {
        self.turn_timeout = timeout;
        self
    }

    /// Extra environment for every agy process this driver starts.
    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    fn settings_path(&self) -> PathBuf {
        self.gemini_dir.join(&self.app_data_dir).join("settings.json")
    }

    pub fn settings_ok(&self) -> bool {
        std::fs::read_to_string(self.settings_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .is_some_and(|v| v == settings())
    }

    /// Our own app data dir keeps the user's login and memory apart; its settings hold exactly `settings()`.
    pub fn ensure_settings(&self) -> std::io::Result<()> {
        if self.settings_ok() {
            return Ok(());
        }
        let path = self.settings_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, format!("{}\n", settings()))?;
        std::fs::rename(tmp, path)
    }

    /// agy leaves an empty crash_*.log for every process stopped on close.
    pub fn prune_crash_stubs(&self) {
        let Ok(entries) = std::fs::read_dir(self.gemini_dir.join(&self.app_data_dir).join("crashes")) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("crash_") && name.ends_with(".log") && entry.metadata().is_ok_and(|m| m.len() == 0) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// `agy models` prints one `id<TAB>name` per line.
pub fn parse_models(out: &str) -> Vec<ModelInfo> {
    out.lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(id, name)| ModelInfo { id: id.trim().to_string(), name: name.trim().to_string(), desc: String::new(), efforts: Vec::new() })
        .collect()
}

#[async_trait]
impl ProviderDriver for AgyDriver {
    fn name(&self) -> &'static str {
        "agy"
    }

    fn experimental(&self) -> bool {
        false
    }

    fn binary(&self) -> Option<PathBuf> {
        match &self.binary {
            Some(path) => path.is_file().then(|| path.clone()),
            None => binaries::resolve("agy", Some("AGY_CLI_PATH")),
        }
    }

    fn capabilities(&self) -> BTreeSet<Cap> {
        BTreeSet::from([Cap::Resume, Cap::Interrupt, Cap::SystemPrompt, Cap::WriteGuard, Cap::ToolAllowlist, Cap::NoUserContext])
    }

    async fn models(&self) -> Vec<ModelInfo> {
        let Some(binary) = self.binary() else { return Vec::new() };
        let mut cmd = tokio::process::Command::new(binary);
        cmd.arg("models").envs(&self.env).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
        match tokio::time::timeout(Duration::from_secs(30), cmd.output()).await {
            Ok(Ok(out)) => parse_models(&String::from_utf8_lossy(&out.stdout)),
            _ => Vec::new(),
        }
    }

    async fn open(&self, spec: SessionSpec) -> Result<Arc<dyn ProviderSession>, TurnError> {
        if self.binary().is_none() {
            return Err(TurnError::new(TurnCode::ProviderUnavailable, "The agy CLI was not found on this machine."));
        }
        self.ensure_settings()
            .map_err(|e| TurnError::new(TurnCode::Cli, format!("Antigravity settings could not be written: {e}")))?;
        self.prune_crash_stubs();
        let session = AgySession::new(self.clone(), spec);
        session.start().await?;
        Ok(Arc::new(session))
    }
}
