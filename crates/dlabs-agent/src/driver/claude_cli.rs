//! Headless Claude Code CLI driver speaking the stream-json control protocol (port of aichatd claude_client.py).

use super::AgentDriver;
use crate::error::AgentError;
use crate::permission::{PermissionChecker, ToolDecision, WriteGuardPermissionChecker};
use crate::types::{AgentEvent, Message, ModelInfo, SessionConfig, TokenUsage, TurnResult};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use crate::provider::binaries::{self, env_nonempty, home_dir, is_runnable};

pub const SCOPED_SERVER: &str = "scope";
pub const WRITE_TOOLS: &str = "Write|Edit|MultiEdit|NotebookEdit";
/// Models an isolated (contact) turn may ask for; a closed list, so a caller can never raise the cost.
pub const ISOLATED_MODELS: [&str; 2] = ["haiku", "sonnet"];
pub const MISSING_TRANSCRIPT_MARKER: &str = "No conversation found with session ID";
const CREDENTIAL_ERROR_MARKERS: [&str; 3] = ["not logged in", "login expired", "please run /login"];
const ISOLATED_ENV: [(&str, &str); 2] = [
    ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
];
const OAUTH_TOKEN_ENV: &str = "CLAUDE_CODE_OAUTH_TOKEN";

/// Driver running one headless Claude Code CLI process per turn; `--resume` carries the conversation.
#[derive(Debug, Clone)]
pub struct ClaudeCliDriver {
    pub cli_path: Option<PathBuf>,
    pub workspace_dir: PathBuf,
    pub isolated_model: String,
    pub isolated_max_budget_usd: f64,
    fallback_token: Option<String>,
    fallback_active: Arc<AtomicBool>,
}

impl Default for ClaudeCliDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl ClaudeCliDriver {
    pub fn new() -> Self {
        let home = home_dir();
        Self {
            cli_path: Self::detect_cli_path(),
            workspace_dir: env_nonempty("AICHAT_WORKSPACE")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".dlabsos/ai-chat/workspace")),
            isolated_model: env_nonempty("AICHATD_ISOLATED_MODEL").unwrap_or_else(|| "haiku".to_string()),
            isolated_max_budget_usd: env_nonempty("AICHATD_ISOLATED_MAX_BUDGET_USD")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.05),
            fallback_token: env_nonempty(OAUTH_TOKEN_ENV),
            fallback_active: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn with_cli_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.cli_path = Some(path.into());
        self
    }

    pub fn with_workspace_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.workspace_dir = dir.into();
        self
    }

    /// Mirror of aichatd `resolve_claude_cli_path`: explicit override, then common install dirs plus PATH.
    pub fn detect_cli_path() -> Option<PathBuf> {
        binaries::resolve("claude", Some("CLAUDE_CLI_PATH"))
    }

    pub fn is_available(&self) -> bool {
        self.cli_path.as_ref().is_some_and(|p| is_runnable(p))
    }

    /// `keychain`/`cli_login` normally, `fallback_token` once the .env token took over.
    pub fn auth_mode(&self) -> &'static str {
        if self.fallback_active.load(Ordering::SeqCst) {
            "fallback_token"
        } else if cfg!(windows) {
            "cli_login"
        } else {
            "keychain"
        }
    }

    pub fn fallback_token_configured(&self) -> bool {
        self.fallback_token.is_some()
    }

    fn activate_fallback(&self, reason: &str) -> bool {
        if self.fallback_token.is_none() || self.fallback_active.swap(true, Ordering::SeqCst) {
            return false;
        }
        tracing::warn!(
            "CLI login credentials unreadable ({reason}); switching to CLAUDE_CODE_OAUTH_TOKEN. Restore the login with `claude login`."
        );
        true
    }

    fn base_command(&self, cli_path: &Path, isolated: bool) -> Command {
        let mut cmd = Command::new(cli_path);
        cmd.arg("-p")
            .arg("--verbose")
            .arg("--output-format")
            .arg("stream-json")
            .arg("--input-format")
            .arg("stream-json");
        // The CLI ranks the token above the Keychain login, so it is only passed once the fallback is active.
        cmd.env_remove(OAUTH_TOKEN_ENV);
        if self.fallback_active.load(Ordering::SeqCst)
            && let Some(ref token) = self.fallback_token
        {
            cmd.env(OAUTH_TOKEN_ENV, token);
        }
        apply_identity_env(&mut cmd);
        if isolated {
            for (k, v) in ISOLATED_ENV {
                cmd.env(k, v);
            }
        }
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        cmd.kill_on_drop(true);
        cmd
    }

    /// Builds the CLI arguments like aichatd `build_options`; returns the MCP config temp file to keep alive.
    fn apply_options(
        &self,
        cmd: &mut Command,
        config: &SessionConfig,
        started: bool,
    ) -> Result<Option<tempfile::NamedTempFile>, AgentError> {
        let mut mcp_servers = config.mcp_servers.clone();
        if config.isolated {
            cmd.current_dir(contact_dir(&self.workspace_dir)?);
            cmd.arg("--tools").arg("");
            mcp_servers = mcp_servers.filter(|m| m.len() == 1 && m.contains_key(SCOPED_SERVER));
            let model = config.model.as_deref().filter(|m| ISOLATED_MODELS.contains(m)).unwrap_or(&self.isolated_model);
            cmd.arg("--model").arg(model);
            cmd.arg("--strict-mcp-config");
            cmd.arg("--setting-sources").arg("");
            cmd.arg("--permission-mode").arg("default");
            cmd.arg("--restricted");
            cmd.arg("--max-budget-usd").arg(self.isolated_max_budget_usd.to_string());
            if mcp_servers.is_some() {
                cmd.arg("--allowedTools").arg(format!("mcp__{SCOPED_SERVER}"));
            }
        } else {
            let cwd = config.cwd.clone().unwrap_or_else(|| self.workspace_dir.clone());
            std::fs::create_dir_all(&cwd)?;
            cmd.current_dir(cwd);
            cmd.arg("--permission-mode").arg("bypassPermissions");
            cmd.arg("--setting-sources").arg("user");
            let tools = config
                .tools
                .clone()
                .unwrap_or_else(|| vec!["Read".into(), "Write".into(), "Edit".into()]);
            cmd.arg("--tools").arg(tools.join(","));
            cmd.arg("--dangerously-skip-permissions");
            if let Some(ref model) = config.model {
                cmd.arg("--model").arg(model);
            }
            if let Some(ref effort) = config.effort {
                cmd.arg("--effort").arg(effort);
            }
            if let Some(budget) = config.max_budget_usd {
                cmd.arg("--max-budget-usd").arg(budget.to_string());
            }
        }
        if let Some(ref prompt) = config.system_prompt
            && !prompt.is_empty()
        {
            // A raw system prompt replaces the Claude Code prompt, like the SDK's string system_prompt.
            cmd.arg("--system-prompt").arg(prompt);
        }
        if started {
            cmd.arg("--resume").arg(&config.session_id);
        } else {
            cmd.arg("--session-id").arg(&config.session_id);
        }

        let Some(servers) = mcp_servers.filter(|m| !m.is_empty()) else {
            return Ok(None);
        };
        let mut map = serde_json::Map::new();
        for (name, srv) in servers {
            map.insert(name, serde_json::to_value(srv)?);
        }
        let mut tmp = tempfile::NamedTempFile::new()?;
        std::io::Write::write_all(&mut tmp, serde_json::to_string(&json!({ "mcpServers": map }))?.as_bytes())?;
        cmd.arg("--mcp-config").arg(tmp.path());
        Ok(Some(tmp))
    }

    async fn run_once(
        &self,
        config: &SessionConfig,
        started: bool,
        prompt: &str,
        event_tx: &mpsc::Sender<AgentEvent>,
        cancel: &CancellationToken,
        checker: Option<(Arc<dyn PermissionChecker>, Option<&'static str>)>,
    ) -> Result<TurnResult, AgentError> {
        let cli_path = self
            .cli_path
            .as_ref()
            .ok_or_else(|| AgentError::Process("The claude CLI binary was not found by aichatd.".into()))?;
        let mut cmd = self.base_command(cli_path, config.isolated);
        let _mcp_file = self.apply_options(&mut cmd, config, started)?;
        let mut child = cmd
            .spawn()
            .map_err(|e| AgentError::Process(format!("Failed to spawn Claude CLI ({}): {e}", cli_path.display())))?;
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| AgentError::Process("Child stdin pipe unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AgentError::Process("Child stdout pipe unavailable".into()))?;

        let hooks = checker.as_ref().map(|(_, matcher)| {
            json!({ "PreToolUse": [{ "matcher": matcher, "hookCallbackIds": ["hook_0"] }] })
        });
        write_line(
            &mut stdin,
            &json!({
                "type": "control_request",
                "request_id": "req_init",
                "request": { "subtype": "initialize", "hooks": hooks },
            }),
        )
        .await?;
        write_line(
            &mut stdin,
            &json!({
                "type": "user",
                "session_id": "",
                "parent_tool_use_id": null,
                "message": { "role": "user", "content": prompt },
            }),
        )
        .await?;

        let mut stdin = Some(stdin);
        let mut lines = BufReader::new(stdout).lines();
        let mut outcome: Option<Result<TurnResult, AgentError>> = None;

        while outcome.is_none() {
            let line = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = event_tx.send(AgentEvent::Done { stop_reason: Some("cancelled".into()), cancelled: true }).await;
                    return Err(AgentError::Cancelled);
                }
                res = lines.next_line() => match res? {
                    Some(line) => line,
                    None => break,
                }
            };
            let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
                continue;
            };
            match val.get("type").and_then(Value::as_str).unwrap_or("") {
                "assistant" => {
                    let blocks = val.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
                    for block in blocks {
                        match block.get("type").and_then(Value::as_str) {
                            Some("text") => {
                                if let Some(text) = block.get("text").and_then(Value::as_str) {
                                    let _ = event_tx.send(AgentEvent::TextDelta { delta: text.to_string() }).await;
                                }
                            }
                            Some("tool_use") => {
                                let _ = event_tx
                                    .send(AgentEvent::ToolUse {
                                        id: str_field(&block, "id"),
                                        name: str_field(&block, "name"),
                                        input: block.get("input").cloned().unwrap_or_else(|| json!({})),
                                    })
                                    .await;
                            }
                            _ => {}
                        }
                    }
                }
                "user" => {
                    let blocks = val.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
                    for block in blocks.iter().filter(|b| b.get("type").and_then(Value::as_str) == Some("tool_result")) {
                        let output = match block.get("content") {
                            Some(Value::String(s)) => s.clone(),
                            Some(other) => other.to_string(),
                            None => String::new(),
                        };
                        let _ = event_tx
                            .send(AgentEvent::ToolResult {
                                id: str_field(block, "tool_use_id"),
                                output,
                                is_error: block.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                            })
                            .await;
                    }
                }
                "control_request" => {
                    let request_id = str_field(&val, "request_id");
                    let request = val.get("request").cloned().unwrap_or_default();
                    let response = match request.get("subtype").and_then(Value::as_str) {
                        Some("hook_callback") => {
                            let input = request.get("input").cloned().unwrap_or_default();
                            let tool = input.get("tool_name").and_then(Value::as_str).unwrap_or("");
                            let tool_input = input.get("tool_input").cloned().unwrap_or_default();
                            match checker.as_ref() {
                                Some((c, _)) => match c.check_tool_permission(tool, &tool_input).await {
                                    ToolDecision::Deny { reason } => json!({ "hookSpecificOutput": {
                                        "hookEventName": "PreToolUse",
                                        "permissionDecision": "deny",
                                        "permissionDecisionReason": reason,
                                    }}),
                                    _ => json!({}),
                                },
                                None => json!({}),
                            }
                        }
                        Some("can_use_tool") => json!({ "behavior": "deny", "message": "Tool not allowed in this session." }),
                        _ => json!({}),
                    };
                    if let Some(ref mut w) = stdin {
                        write_line(
                            w,
                            &json!({
                                "type": "control_response",
                                "response": { "subtype": "success", "request_id": request_id, "response": response },
                            }),
                        )
                        .await?;
                    }
                }
                "result" => {
                    let cost_usd = val.get("total_cost_usd").and_then(Value::as_f64).unwrap_or(0.0);
                    let subtype = val.get("subtype").and_then(Value::as_str).unwrap_or("");
                    let text = val.get("result").and_then(Value::as_str).unwrap_or("").to_string();
                    let is_error = val.get("is_error").and_then(Value::as_bool).unwrap_or(false) || subtype.starts_with("error");
                    if is_error {
                        let message = if text.is_empty() { "Claude Code CLI reported an error.".to_string() } else { text };
                        let _ = event_tx.send(AgentEvent::Error { message: message.clone() }).await;
                        outcome = Some(Err(AgentError::Turn {
                            message,
                            cost_usd,
                            budget_exceeded: subtype == "error_max_budget_usd",
                        }));
                    } else {
                        let usage = TokenUsage {
                            input_tokens: val.pointer("/usage/input_tokens").and_then(Value::as_u64).unwrap_or(0),
                            output_tokens: val.pointer("/usage/output_tokens").and_then(Value::as_u64).unwrap_or(0),
                        };
                        let _ = event_tx.send(AgentEvent::Usage { input_tokens: usage.input_tokens, output_tokens: usage.output_tokens }).await;
                        let _ = event_tx.send(AgentEvent::Cost { cost_usd }).await;
                        let _ = event_tx.send(AgentEvent::Done { stop_reason: Some("stop".into()), cancelled: false }).await;
                        outcome = Some(Ok(TurnResult { reply: text, cost_usd, usage, cancelled: false }));
                    }
                    // Closing stdin ends the CLI's input stream so the process exits.
                    stdin = None;
                }
                _ => {}
            }
        }
        drop(stdin);
        let _ = child.wait().await;
        outcome.unwrap_or_else(|| {
            Err(AgentError::Turn { message: "No reply from the Claude Code CLI.".into(), cost_usd: 0.0, budget_exceeded: false })
        })
    }
}

#[async_trait]
impl AgentDriver for ClaudeCliDriver {
    async fn run_turn(
        &self,
        config: &SessionConfig,
        _history: &[Message],
        prompt: &str,
        event_tx: mpsc::Sender<AgentEvent>,
        cancel: CancellationToken,
        permission_checker: Option<Arc<dyn PermissionChecker>>,
    ) -> Result<TurnResult, AgentError> {
        let checker: Option<(Arc<dyn PermissionChecker>, Option<&'static str>)> = match (&config.peer_state_url, config.isolated) {
            (Some(url), false) => Some((Arc::new(WriteGuardPermissionChecker::new(Some(url.clone()))), Some(WRITE_TOOLS))),
            _ => permission_checker.map(|c| (c, None)),
        };
        let mut started = config.started;
        let mut result = self.run_once(config, started, prompt, &event_tx, &cancel, checker.clone()).await;
        // The transcript can be gone (CLI cleanup, other machine); start fresh under the same id.
        if started && matches!(&result, Err(AgentError::Turn { message, .. }) if message.contains(MISSING_TRANSCRIPT_MARKER)) {
            started = false;
            result = self.run_once(config, started, prompt, &event_tx, &cancel, checker.clone()).await;
        }
        if let Err(AgentError::Turn { message, cost_usd, budget_exceeded: false }) = &result
            && is_credential_error(message)
            && self.activate_fallback(message)
        {
            let first_cost = *cost_usd;
            result = match self.run_once(config, started, prompt, &event_tx, &cancel, checker).await {
                Ok(mut r) => {
                    r.cost_usd += first_cost;
                    Ok(r)
                }
                Err(AgentError::Turn { message, cost_usd, budget_exceeded }) => {
                    Err(AgentError::Turn { message, cost_usd: cost_usd + first_cost, budget_exceeded })
                }
                Err(e) => Err(e),
            };
        }
        result
    }

    /// Reads the CLI's own model menu from the `initialize` control response without sending a turn.
    async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        let cli_path = self
            .cli_path
            .as_ref()
            .ok_or_else(|| AgentError::Process("The claude CLI binary was not found by aichatd.".into()))?;
        let mut cmd = self.base_command(cli_path, false);
        std::fs::create_dir_all(&self.workspace_dir)?;
        cmd.current_dir(&self.workspace_dir)
            .arg("--setting-sources")
            .arg("user")
            .arg("--tools")
            .arg("")
            .arg("--strict-mcp-config");
        let mut child = cmd.spawn().map_err(|e| AgentError::Process(format!("Failed to spawn Claude CLI: {e}")))?;
        let mut stdin = child.stdin.take().ok_or_else(|| AgentError::Process("Child stdin pipe unavailable".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| AgentError::Process("Child stdout pipe unavailable".into()))?;
        write_line(
            &mut stdin,
            &json!({ "type": "control_request", "request_id": "req_models", "request": { "subtype": "initialize", "hooks": null } }),
        )
        .await?;
        let mut lines = BufReader::new(stdout).lines();
        let mut models = None;
        while let Some(line) = lines.next_line().await? {
            let Ok(val) = serde_json::from_str::<Value>(line.trim()) else { continue };
            if val.get("type").and_then(Value::as_str) == Some("control_response") {
                if val.pointer("/response/subtype").and_then(Value::as_str) == Some("error") {
                    let _ = child.kill().await;
                    return Err(AgentError::Process(val.pointer("/response/error").and_then(Value::as_str).unwrap_or("initialize failed").into()));
                }
                models = Some(models_from_server_info(val.pointer("/response/response").unwrap_or(&Value::Null)));
                break;
            }
        }
        drop(stdin);
        let _ = child.kill().await;
        models.ok_or_else(|| AgentError::Process("Claude CLI exited before reporting its models".into()))
    }
}

/// The CLI's displayName is often just the family ("Opus") while the description leads with
/// the version it resolves to ("Opus 5.5 · Best for..."); use that versioned lead when it matches.
pub fn versioned_label(name: &str, description: &str, id: &str) -> String {
    let name = name.trim();
    let family = name.split_whitespace().next().unwrap_or("");
    let lead = description.split(" · ").next().unwrap_or("").trim();
    if !family.is_empty() && lead.len() > family.len() {
        let prefix_matches = lead
            .get(..family.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(family));
        if prefix_matches {
            let rest = &lead[family.len()..];
            if rest.starts_with(char::is_whitespace)
                && rest.trim_start().starts_with(|c: char| c.is_ascii_digit())
            {
                return lead.to_string();
            }
        }
    }
    if !name.is_empty() { name.to_string() } else { id.to_string() }
}

/// The CLI's model menu reshaped like aichatd; entries without a value, `"default"`, or >100 chars are dropped.
pub fn models_from_server_info(info: &Value) -> Vec<ModelInfo> {
    info.get("models")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|m| {
                    let value = m.get("value").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    if value.is_empty() || value == "default" || value.len() > 100 {
                        return None;
                    }
                    let display = m.get("displayName").and_then(Value::as_str).unwrap_or("");
                    let desc = m.get("description").and_then(Value::as_str).unwrap_or("").to_string();
                    Some(ModelInfo {
                        name: versioned_label(display, &desc, &value),
                        desc,
                        efforts: m
                            .get("supportedEffortLevels")
                            .and_then(Value::as_array)
                            .map(|e| e.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                            .unwrap_or_default(),
                        id: value,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn is_credential_error(message: &str) -> bool {
    let lowered = message.to_lowercase();
    CREDENTIAL_ERROR_MARKERS.iter().any(|m| lowered.contains(m))
}

async fn write_line(stdin: &mut ChildStdin, value: &Value) -> Result<(), AgentError> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|e| AgentError::Process(format!("Failed to write to Claude CLI stdin: {e}")))?;
    stdin.flush().await.map_err(|e| AgentError::Process(format!("Failed to flush Claude CLI stdin: {e}")))
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Isolated-session folder, emptied on every use because `@file` references in cwd stay readable.
fn contact_dir(workspace: &Path) -> Result<PathBuf, AgentError> {
    let path = workspace.parent().unwrap_or(workspace).join("contact");
    std::fs::create_dir_all(&path)?;
    for entry in std::fs::read_dir(&path)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_dir() && !ft.is_symlink() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    if std::fs::read_dir(&path)?.next().is_some() {
        return Err(AgentError::Internal(format!("Contact folder {} could not be emptied.", path.display())));
    }
    Ok(path)
}

/// `claude` looks up Keychain credentials by USER; supervised children may lack USER/HOME.
fn apply_identity_env(cmd: &mut Command) {
    let (user_var, home_var) = if cfg!(windows) { ("USERNAME", "USERPROFILE") } else { ("USER", "HOME") };
    let home = home_dir();
    if env_nonempty(user_var).is_none() {
        let name = env_nonempty("LOGNAME")
            .or_else(|| home.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        cmd.env(user_var, name);
    }
    if env_nonempty(home_var).is_none() {
        cmd.env(home_var, &home);
    }
}

#[cfg(test)]
mod models_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn label_uses_versioned_description_lead_only_for_same_family() {
        assert_eq!(versioned_label("Opus", "Opus 5.5 · Best for everyday tasks", "opus"), "Opus 5.5");
        assert_eq!(
            versioned_label("Sonnet (1M context)", "Sonnet 5.5 (1M context) · Long sessions", "sonnet[1m]"),
            "Sonnet 5.5 (1M context)"
        );
        assert_eq!(
            versioned_label("Opus 5", "Newer version available · select Opus for Opus 5.5", "claude-opus-5"),
            "Opus 5"
        );
        assert_eq!(versioned_label("Opus", "Opus is the most capable model", "opus"), "Opus");
        assert_eq!(versioned_label("", "", "haiku"), "haiku");
    }

    #[test]
    fn server_info_models_apply_version_labels_and_drop_default() {
        let info = json!({
            "models": [
                { "value": "default", "displayName": "Default" },
                { "value": "claude-opus-4-6", "displayName": "Opus", "description": "Opus 4.6 · Most capable" },
                { "value": "haiku", "displayName": "", "description": "" }
            ]
        });
        let models = models_from_server_info(&info);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "claude-opus-4-6");
        assert_eq!(models[0].name, "Opus 4.6");
        assert_eq!(models[1].id, "haiku");
        assert_eq!(models[1].name, "haiku");
    }
}
