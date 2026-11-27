//! Experimental Codex CLI driver: one `codex exec --json` process per turn. Built from `codex exec --help`; RESUME is unverified.

use super::{Cap, ProviderDriver, ProviderSession, ProviderTurn, SessionSpec, TurnCode, TurnError, binaries};
use crate::types::{ModelInfo, TokenUsage};
use async_trait::async_trait;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

pub fn sandbox_for(tools: Option<&[String]>) -> &'static str {
    let writes = tools.unwrap_or(&[]).iter().any(|t| matches!(t.as_str(), "Write" | "Edit" | "Bash"));
    if writes { "workspace-write" } else { "read-only" }
}

pub fn toml_string(value: &str) -> String {
    Value::String(value.to_string()).to_string()
}

/// Codex JSONL: thread id from `thread.started`, the last agent message, usage from `turn.completed`.
pub fn parse_events(lines: &[&str]) -> Result<(String, Option<String>, TokenUsage), TurnError> {
    let (mut reply, mut thread, mut usage) = (String::new(), None, TokenUsage::default());
    for line in lines {
        let Ok(event) = serde_json::from_str::<Value>(line) else { continue };
        match event.get("type").and_then(Value::as_str) {
            Some("thread.started") => {
                if let Some(t) = event.get("thread_id").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    thread = Some(t.to_string());
                }
            }
            Some("item.completed") => {
                let item = event.get("item").cloned().unwrap_or(Value::Null);
                let kind = item.get("type").and_then(Value::as_str);
                if matches!(kind, Some("agent_message" | "assistant_message"))
                    && let Some(text) = item.get("text").and_then(Value::as_str).filter(|t| !t.is_empty())
                {
                    reply = text.to_string();
                }
            }
            Some("turn.completed") => {
                if let Some(u) = event.get("usage") {
                    let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                    usage = TokenUsage { input_tokens: n("input_tokens"), output_tokens: n("output_tokens") };
                }
            }
            Some("error" | "turn.failed") => {
                let message = event
                    .get("message")
                    .and_then(Value::as_str)
                    .or_else(|| event.get("error").and_then(|e| e.get("message")).and_then(Value::as_str))
                    .unwrap_or("Codex reported an error.");
                return Err(TurnError::new(TurnCode::Cli, message));
            }
            _ => {}
        }
    }
    Ok((reply, thread, usage))
}

#[derive(Debug)]
pub struct CodexSession {
    driver: CodexDriver,
    spec: SessionSpec,
    resume_handle: Mutex<Option<String>>,
    running: Mutex<Option<CancellationToken>>,
    interrupted: AtomicBool,
}

impl CodexSession {
    pub fn new(driver: CodexDriver, spec: SessionSpec) -> Self {
        let handle = spec.resume_handle.clone();
        Self { driver, spec, resume_handle: Mutex::new(handle), running: Mutex::new(None), interrupted: AtomicBool::new(false) }
    }

    fn handle(&self) -> Option<String> {
        self.resume_handle.lock().ok().and_then(|h| h.clone())
    }

    /// Exec options go before `resume` (it rejects -C/-s); the prompt comes on stdin, so user text is never a flag; bearer tokens travel as env vars, not argv.
    pub fn command(&self) -> (Vec<String>, BTreeMap<String, String>) {
        let binary = self.driver.binary().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "codex".into());
        let mut argv = vec![
            binary,
            "exec".into(),
            "--json".into(),
            "--skip-git-repo-check".into(),
            // The user's ~/.codex rules do not apply to a DLabsOS turn; the package ships its own prompt.
            "--ignore-rules".into(),
            "-C".into(),
            self.spec.cwd.to_string_lossy().into_owned(),
            "-s".into(),
            sandbox_for(self.spec.tools.as_deref()).into(),
        ];
        let mut env = BTreeMap::new();
        env.insert("CODEX_HOME".to_string(), self.driver.home().to_string_lossy().into_owned());
        if let Some(model) = self.spec.model.as_deref().filter(|m| !m.is_empty()) {
            argv.extend(["-m".into(), model.to_string()]);
        }
        for (index, (name, server)) in self.spec.mcp_servers.iter().enumerate() {
            argv.extend(["-c".into(), format!("mcp_servers.{name}.url={}", toml_string(&server.url))]);
            let mut headers = server.headers.clone();
            let auth = headers.remove("Authorization").unwrap_or_default();
            if let Some(token) = auth.strip_prefix("Bearer ") {
                let var = format!("DLABS_MCP_TOKEN_{index}");
                env.insert(var.clone(), token.to_string());
                argv.extend(["-c".into(), format!("mcp_servers.{name}.bearer_token_env_var={}", toml_string(&var))]);
            }
            if !headers.is_empty() {
                let table: Vec<String> = headers.iter().map(|(k, v)| format!("{} = {}", toml_string(k), toml_string(v))).collect();
                argv.extend(["-c".into(), format!("mcp_servers.{name}.http_headers={{{}}}", table.join(", "))]);
            }
        }
        if let Some(handle) = self.handle() {
            argv.extend(["resume".into(), handle]);
        }
        argv.push("-".into());
        (argv, env)
    }

    pub fn prompt(&self, text: &str) -> String {
        match self.spec.system_prompt.as_deref().filter(|p| !p.is_empty()) {
            Some(persona) if self.handle().is_none() => format!("{persona}\n\n{text}"),
            _ => text.to_string(),
        }
    }
}

#[async_trait]
impl ProviderSession for CodexSession {
    fn resume_handle(&self) -> Option<String> {
        self.handle()
    }

    async fn run_turn(&self, text: &str) -> Result<ProviderTurn, TurnError> {
        let (argv, extra_env) = self.command();
        self.interrupted.store(false, Ordering::SeqCst);
        let mut cmd = tokio::process::Command::new(&argv[0]);
        cmd.args(&argv[1..])
            .current_dir(&self.spec.cwd)
            .envs(&self.driver.env)
            .envs(&self.spec.env)
            .envs(&extra_env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().map_err(|e| TurnError::new(TurnCode::Cli, format!("Codex could not start: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(self.prompt(text).as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
        let cancel = CancellationToken::new();
        if let Ok(mut r) = self.running.lock() {
            *r = Some(cancel.clone());
        }
        let deadline = self.driver.turn_timeout.unwrap_or(Duration::MAX);
        let output = tokio::select! {
            out = tokio::time::timeout(deadline, child.wait_with_output()) => out,
            () = cancel.cancelled() => Ok(Err(std::io::Error::other("cancelled"))),
        };
        if let Ok(mut r) = self.running.lock() {
            r.take();
        }
        if self.interrupted.load(Ordering::SeqCst) {
            return Err(TurnError::new(TurnCode::Cancelled, "The turn was cancelled."));
        }
        let output = match output {
            Err(_) => return Err(TurnError::new(TurnCode::Timeout, "Codex did not answer in time.")),
            Ok(Err(e)) => return Err(TurnError::new(TurnCode::Cli, format!("Codex failed: {e}"))),
            Ok(Ok(out)) => out,
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = stdout.lines().collect();
        let (reply, thread, usage) = parse_events(&lines)?;
        if !output.status.success() && reply.is_empty() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let start = err.len().saturating_sub(500);
            let start = (start..err.len()).find(|i| err.is_char_boundary(*i)).unwrap_or(err.len());
            let message = if err.is_empty() { "Codex exited with an error.".to_string() } else { err[start..].to_string() };
            let code = if message.to_lowercase().contains("login") { TurnCode::Auth } else { TurnCode::Cli };
            return Err(TurnError::new(code, message));
        }
        if let Some(thread) = thread
            && let Ok(mut h) = self.resume_handle.lock()
        {
            *h = Some(thread);
        }
        Ok(ProviderTurn { reply, resume_handle: self.handle(), usage, cost_usd: 0.0, cost_known: false })
    }

    async fn interrupt(&self) {
        if let Some(cancel) = self.running.lock().ok().and_then(|r| r.clone()) {
            self.interrupted.store(true, Ordering::SeqCst);
            cancel.cancel();
        }
    }

    async fn close(&self) {
        self.interrupt().await;
    }
}

#[derive(Debug, Clone)]
pub struct CodexDriver {
    home: Option<PathBuf>,
    pub turn_timeout: Option<Duration>,
    binary: Option<PathBuf>,
    env: BTreeMap<String, String>,
}

impl Default for CodexDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl CodexDriver {
    pub fn new() -> Self {
        Self { home: None, turn_timeout: Some(Duration::from_secs(600)), binary: None, env: BTreeMap::new() }
    }

    pub fn with_binary(mut self, path: impl Into<PathBuf>) -> Self {
        self.binary = Some(path.into());
        self
    }

    pub fn with_home(mut self, home: impl Into<PathBuf>) -> Self {
        self.home = Some(home.into());
        self
    }

    /// Codex keeps its credentials per home; DLabsOS gives it its own, never the user's `~/.codex`.
    pub fn home(&self) -> PathBuf {
        self.home.clone().unwrap_or_else(default_home)
    }

    pub fn with_env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }
}

#[async_trait]
impl ProviderDriver for CodexDriver {
    fn name(&self) -> &'static str {
        "codex"
    }

    fn experimental(&self) -> bool {
        true
    }

    fn binary(&self) -> Option<PathBuf> {
        match &self.binary {
            Some(path) => path.is_file().then(|| path.clone()),
            None => binaries::resolve("codex", Some("CODEX_CLI_PATH")),
        }
    }

    fn capabilities(&self) -> BTreeSet<Cap> {
        BTreeSet::from([Cap::Resume, Cap::Interrupt])
    }

    async fn models(&self) -> Vec<ModelInfo> {
        Vec::new()
    }

    fn unavailable_reason(&self) -> Option<String> {
        if self.binary().is_none() {
            return Some("The codex CLI was not found on this machine.".to_string());
        }
        if !self.home().join("auth.json").is_file() {
            return Some(format!(
                "Codex needs its own login for DLabsOS: run `codex login` with CODEX_HOME={} once in a terminal.",
                self.home().display()
            ));
        }
        None
    }

    async fn open(&self, spec: SessionSpec) -> Result<Arc<dyn ProviderSession>, TurnError> {
        if let Some(reason) = self.unavailable_reason() {
            return Err(TurnError::new(TurnCode::ProviderUnavailable, reason));
        }
        Ok(Arc::new(CodexSession::new(self.clone(), spec)))
    }
}

pub const HOME_DIR: &str = ".codex-dlabsos";

/// `DLABS_CODEX_HOME` wins (tests, custom installs), else a dedicated home under the user profile.
pub fn default_home() -> PathBuf {
    binaries::env_nonempty("DLABS_CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| binaries::home_dir().join(HOME_DIR))
}
