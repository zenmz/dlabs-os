//! Headless Claude Code CLI execution driver with stream-json protocol.

use super::AgentDriver;
use crate::error::AgentError;
use crate::permission::PermissionChecker;
use crate::types::{
    AgentEvent, Message, ModelInfo, SessionConfig, TokenUsage, TurnResult,
};
use async_trait::async_trait;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Driver running headless Claude Code CLI subprocesses using stream-json protocol.
#[derive(Debug, Clone)]
pub struct ClaudeCliDriver {
    pub cli_path: Option<PathBuf>,
}

impl Default for ClaudeCliDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl ClaudeCliDriver {
    pub fn new() -> Self {
        Self {
            cli_path: Self::detect_cli_path(),
        }
    }

    pub fn with_cli_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.cli_path = Some(path.into());
        self
    }

    /// Resolves the path to the `claude` executable across OS environments.
    pub fn detect_cli_path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("CLAUDE_CLI_PATH") {
            let path = PathBuf::from(p);
            if path.is_file() {
                return Some(path);
            }
        }

        // Check common home directories first
        if let Ok(home) = std::env::var("HOME") {
            let local_bin = PathBuf::from(&home).join(".local/bin/claude");
            if local_bin.is_file() {
                return Some(local_bin);
            }
        }

        let candidates = [
            "/usr/local/bin/claude",
            "/opt/homebrew/bin/claude",
            "/usr/bin/claude",
        ];
        for candidate in candidates {
            let path = Path::new(candidate);
            if path.is_file() {
                return Some(path.to_path_buf());
            }
        }

        // On Windows
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                let win_path = PathBuf::from(appdata).join("npm").join("claude.cmd");
                if win_path.is_file() {
                    return Some(win_path);
                }
            }
        }

        None
    }

    pub fn is_available(&self) -> bool {
        self.cli_path.as_ref().map(|p| p.is_file()).unwrap_or(false)
    }

    fn ensure_identity_env(cmd: &mut Command) {
        #[cfg(not(target_os = "windows"))]
        {
            if std::env::var("USER").is_err() {
                let user = std::env::var("LOGNAME")
                    .unwrap_or_else(|_| "zen".to_string());
                cmd.env("USER", user);
            }
            if std::env::var("HOME").is_err()
                && let Some(home) = dirs_home() {
                    cmd.env("HOME", home);
                }
        }
        #[cfg(target_os = "windows")]
        {
            if std::env::var("USERNAME").is_err() {
                cmd.env("USERNAME", "dlabs");
            }
        }
    }
}

fn dirs_home() -> Option<PathBuf> {
    directories::UserDirs::new().map(|u| u.home_dir().to_path_buf())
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
        let cli_path = self.cli_path.as_ref().ok_or_else(|| {
            AgentError::Process("Claude Code CLI executable not found on host".to_string())
        })?;

        let mut cmd = Command::new(cli_path);
        cmd.arg("-p")
            .arg("--verbose")
            .arg("--output-format")
            .arg("stream-json")
            .arg("--input-format")
            .arg("stream-json")
            .arg("--include-partial-messages")
            .arg("--dangerously-skip-permissions");

        if config.started {
            cmd.arg("--resume").arg(&config.session_id);
        } else {
            cmd.arg("--session-id").arg(&config.session_id);
        }

        if let Some(ref model) = config.model {
            cmd.arg("--model").arg(model);
        }

        if let Some(ref prompt_str) = config.system_prompt {
            cmd.arg("--system-prompt").arg(prompt_str);
        }

        if let Some(budget) = config.max_budget_usd {
            cmd.arg("--max-budget-usd").arg(budget.to_string());
        }

        if let Some(ref cwd) = config.cwd {
            cmd.current_dir(cwd);
        }

        let mut _temp_mcp_file = None;
        if let Some(ref mcp_map) = config.mcp_servers {
            let mut servers = HashMap::new();
            for (name, srv) in mcp_map {
                let mut srv_val = serde_json::json!({
                    "type": srv.server_type,
                });
                if let Some(ref url) = srv.url {
                    srv_val["url"] = serde_json::Value::String(url.clone());
                }
                if let Some(ref headers) = srv.headers {
                    srv_val["headers"] = serde_json::to_value(headers).unwrap_or_default();
                }
                if let Some(ref c) = srv.command {
                    srv_val["command"] = serde_json::Value::String(c.clone());
                }
                if let Some(ref a) = srv.args {
                    srv_val["args"] = serde_json::to_value(a).unwrap_or_default();
                }
                servers.insert(name.clone(), srv_val);
            }

            let mcp_json = serde_json::json!({ "mcpServers": servers });
            let mut tmp = tempfile::NamedTempFile::new()
                .map_err(AgentError::Io)?;
            std::io::Write::write_all(&mut tmp, serde_json::to_string(&mcp_json)?.as_bytes())
                .map_err(AgentError::Io)?;

            cmd.arg("--mcp-config").arg(tmp.path());
            cmd.arg("--strict-mcp-config");
            _temp_mcp_file = Some(tmp);
        }

        Self::ensure_identity_env(&mut cmd);

        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            AgentError::Process(format!("Failed to spawn Claude CLI ({}): {e}", cli_path.display()))
        })?;

        // Write stdin JSON line
        let stdin_payload = serde_json::json!({
            "type": "user",
            "message": {
                "role": "user",
                "content": [{"type": "text", "text": prompt}]
            }
        });

        if let Some(mut stdin) = child.stdin.take() {
            let line = format!("{}\n", serde_json::to_string(&stdin_payload)?);
            stdin.write_all(line.as_bytes()).await.map_err(|e| {
                AgentError::Process(format!("Failed to write prompt to child stdin: {e}"))
            })?;
            stdin.flush().await.map_err(|e| {
                AgentError::Process(format!("Failed to flush child stdin: {e}"))
            })?;
        }

        let stdout = child.stdout.take().ok_or_else(|| {
            AgentError::Process("Child stdout pipe unavailable".to_string())
        })?;

        let mut reader = BufReader::new(stdout).lines();
        let mut reply = String::new();
        let mut cost_usd = 0.0f64;
        let mut usage = TokenUsage::default();
        let mut child_exited = false;

        loop {
            let next_line = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = child.kill().await;
                    let _ = event_tx.send(AgentEvent::Done {
                        stop_reason: Some("cancelled".to_string()),
                        cancelled: true,
                    }).await;
                    return Err(AgentError::Cancelled);
                }
                res = reader.next_line() => {
                    match res {
                        Ok(Some(line)) => line,
                        Ok(None) => break,
                        Err(e) => return Err(AgentError::Io(e)),
                    }
                }
            };

            let trimmed = next_line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");

                match msg_type {
                    "assistant" => {
                        if let Some(message) = val.get("message")
                            && let Some(content) = message.get("content").and_then(|c| c.as_array()) {
                                for block in content {
                                    let b_type = block.get("type").and_then(|v| v.as_str()).unwrap_or("");
                                    if b_type == "text" {
                                        if let Some(txt) = block.get("text").and_then(|v| v.as_str()) {
                                            reply.push_str(txt);
                                            let _ = event_tx.send(AgentEvent::TextDelta {
                                                delta: txt.to_string(),
                                            }).await;
                                        }
                                    } else if b_type == "tool_use" {
                                        let tool_id = block.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                        let tool_name = block.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                        let tool_input = block.get("input").cloned().unwrap_or_else(|| serde_json::json!({}));

                                        if let Some(ref checker) = permission_checker {
                                            let decision = checker.check_tool_permission(&tool_name, &tool_input).await;
                                            if !decision.is_allowed() {
                                                let reason = match decision {
                                                    crate::permission::ToolDecision::Deny { reason } => reason,
                                                    _ => "Denied".to_string(),
                                                };
                                                let _ = child.kill().await;
                                                let _ = event_tx.send(AgentEvent::Error {
                                                    message: format!("Tool {tool_name} denied: {reason}"),
                                                }).await;
                                                return Err(AgentError::PermissionDenied(reason));
                                            }
                                        }

                                        let _ = event_tx.send(AgentEvent::ToolUse {
                                            id: tool_id,
                                            name: tool_name,
                                            input: tool_input,
                                        }).await;
                                    }
                                }
                            }
                    }
                    "tool_use" => {
                        let tool_id = val.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let tool_name = val.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let tool_input = val.get("input").cloned().unwrap_or_else(|| serde_json::json!({}));

                        if let Some(ref checker) = permission_checker {
                            let decision = checker.check_tool_permission(&tool_name, &tool_input).await;
                            if !decision.is_allowed() {
                                let reason = match decision {
                                    crate::permission::ToolDecision::Deny { reason } => reason,
                                    _ => "Denied".to_string(),
                                };
                                let _ = child.kill().await;
                                let _ = event_tx.send(AgentEvent::Error {
                                    message: format!("Tool {tool_name} denied: {reason}"),
                                }).await;
                                return Err(AgentError::PermissionDenied(reason));
                            }
                        }

                        let _ = event_tx.send(AgentEvent::ToolUse {
                            id: tool_id,
                            name: tool_name,
                            input: tool_input,
                        }).await;
                    }
                    "tool_result" => {
                        let tool_id = val.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let output = val.get("output").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let is_err = val.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);

                        let _ = event_tx.send(AgentEvent::ToolResult {
                            id: tool_id,
                            output,
                            is_error: is_err,
                        }).await;
                    }
                    "result" => {
                        child_exited = true;
                        cost_usd = val.get("total_cost_usd").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        if let Some(u) = val.get("usage") {
                            usage.input_tokens = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                            usage.output_tokens = u.get("output_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                        }

                        let is_err = val.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
                        let result_txt = val.get("result").and_then(|v| v.as_str()).unwrap_or("");

                        if is_err {
                            let _ = event_tx.send(AgentEvent::Error {
                                message: result_txt.to_string(),
                            }).await;
                            return Err(AgentError::Process(result_txt.to_string()));
                        }

                        if reply.is_empty() && !result_txt.is_empty() {
                            reply = result_txt.to_string();
                        }

                        let _ = event_tx.send(AgentEvent::Usage {
                            input_tokens: usage.input_tokens,
                            output_tokens: usage.output_tokens,
                        }).await;

                        let _ = event_tx.send(AgentEvent::Cost {
                            cost_usd,
                        }).await;

                        let _ = event_tx.send(AgentEvent::Done {
                            stop_reason: Some("stop".to_string()),
                            cancelled: false,
                        }).await;
                    }
                    _ => {}
                }
            }
        }

        let _ = child.wait().await;

        if !child_exited {
            let _ = event_tx.send(AgentEvent::Done {
                stop_reason: Some("closed".to_string()),
                cancelled: false,
            }).await;
        }

        Ok(TurnResult {
            reply,
            cost_usd,
            usage,
            cancelled: false,
        })
    }

    async fn probe_models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        Ok(vec![
            ModelInfo {
                id: "claude-3-7-sonnet-20250219".to_string(),
                name: "Claude 3.7 Sonnet (CLI)".to_string(),
                desc: "Headless Claude CLI model with agentic reasoning".to_string(),
                efforts: vec!["low".to_string(), "medium".to_string(), "high".to_string()],
            },
            ModelInfo {
                id: "claude-3-5-sonnet-20241022".to_string(),
                name: "Claude 3.5 Sonnet (CLI)".to_string(),
                desc: "Balanced speed and intelligence".to_string(),
                efforts: vec![],
            },
        ])
    }
}
