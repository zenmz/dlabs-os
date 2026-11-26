//! Model answers for peers (an isolated model session per asker), thread materials on the opener's node, and the
//! calendar availability that feeds presence: the contracts packages and the agent runtime bind.

use crate::AgentMesh;
use crate::error::{AgentMeshError, MeshResult};
use crate::project_ref::ProjectRef;
use crate::registry::{AgentCall, HandlerError, HandlerOutput};
use crate::support::{db_now, db_time};
use crate::threads::AgentThread;
use async_trait::async_trait;
use futures_util::future::BoxFuture;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::sync::Arc;

pub const SCOPED_TOKEN_TTL_MINUTES: i64 = 30;

/// Token key for a mesh without `APP_KEY` (dev, tests): stored tokens are never plaintext, but only this process reads them back.
pub(crate) fn ephemeral_encrypter() -> dlabs_crypt::Encrypter {
    let (first, second) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(first.as_bytes());
    bytes[16..].copy_from_slice(second.as_bytes());
    dlabs_crypt::Encrypter::new(dlabs_crypt::Key::from_bytes(bytes), Vec::new())
}

/// What a scoped tool may see during one isolated model answer: sender, shared project, thread, and confirmed repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedCall {
    pub capability: String,
    pub sender: String,
    pub project: ProjectRef,
    pub thread_id: Option<String>,
    pub repo_path: Option<String>,
}

/// Sanitizes a peer-written string for one line of a scoped tool result: no control chars, no `<<<`/`>>>`, no `@`.
#[must_use]
pub fn untrusted_line(text: &str, max: usize) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut prev_space = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if (ch == '<' || ch == '>') && i + 2 < chars.len() && chars[i + 1] == ch && chars[i + 2] == ch {
            while i < chars.len() && chars[i] == ch {
                i += 1;
            }
            continue;
        }
        if ch.is_control() || ch.is_whitespace() {
            if !prev_space && !cleaned.is_empty() {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(if ch == '@' { '＠' } else { ch });
            prev_space = false;
        }
        i += 1;
    }
    let trimmed = cleaned.trim();
    if max == 0 {
        return String::new();
    }
    if trimmed.chars().count() > max {
        let mut out: String = trimmed.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        trimmed.to_string()
    }
}

fn normalize_scoped_mcp_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("http://").ok_or_else(|| "scoped_mcp_url must be a loopback http URL.".to_string())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if let Some(after) = authority.strip_prefix('[') {
        let (h, tail) = after.split_once(']').ok_or_else(|| "scoped_mcp_url has invalid IPv6 host.".to_string())?;
        if !tail.is_empty() && !tail.strip_prefix(':').is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
            return Err("scoped_mcp_url has invalid port.".into());
        }
        if h != "::1" {
            return Err("scoped_mcp_url must use a loopback host.".into());
        }
        format!("[{h}]{tail}")
    } else {
        let (h, port) = authority.split_once(':').map_or((authority, None), |(h, p)| (h, Some(p)));
        if !matches!(h, "127.0.0.1" | "localhost") {
            return Err("scoped_mcp_url must use a loopback host.".into());
        }
        if let Some(p) = port
            && (p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err("scoped_mcp_url has invalid port.".into());
        }
        authority.to_string()
    };
    Ok(format!("http://{host}/mcp/agent"))
}

/// Why an isolated answer did not come back.
#[derive(Debug, Clone, PartialEq)]
pub enum AnswerError {
    /// The model daemon cannot answer now; the request waits and is retried.
    Unavailable,
    /// A final failure (refused by the budget when `reason` is set).
    Failed { reason: Option<crate::RefusalReason>, cost: f64 },
}

/// Answers one peer question in an isolated session (`IsolatedAnswerer`): `{text, sources?, tools?, cost?}`.
#[async_trait]
pub trait IsolatedAnswerer: Send + Sync {
    async fn answer(&self, session_key: &str, question: &str, context: &Value) -> Result<Map<String, Value>, AnswerError>;
}

/// The owner's current calendar block (`AvailabilitySource`): `{state: busy|focus, until}` or `None`.
#[async_trait]
pub trait AvailabilitySource: Send + Sync {
    async fn current_block(&self) -> Result<Option<Value>, String>;
}

/// Answers `thread.ask` for a thread this node opened from its materials: `{text, ...}`.
pub type MaterialsResolver = Arc<dyn Fn(AgentThread, String) -> BoxFuture<'static, Result<Map<String, Value>, HandlerError>> + Send + Sync>;

/// One model session per (sender, project, thread) or (sender, project, capability).
#[must_use]
pub fn session_key(call: &AgentCall, per_capability: bool) -> String {
    let scope = match &call.caller.thread_id {
        Some(thread) if per_capability => format!("thread:{thread}|cap:{}", call.capability),
        Some(thread) => format!("thread:{thread}"),
        None => format!("cap:{}", call.capability),
    };
    let encoded = json!([call.caller.peer.clone().unwrap_or_default(), call.caller.project.as_ref().map(crate::ProjectRef::key), scope]).to_string();
    let hash = hex::encode(Sha256::digest(encoded.as_bytes()));
    format!("agent:{}", &hash[..32])
}

impl AgentMesh {
    pub fn set_answerer(&self, answerer: Arc<dyn IsolatedAnswerer>) {
        if let Ok(mut slot) = self.answerer.write() {
            *slot = Some(answerer);
        }
    }

    #[must_use]
    pub fn has_answerer(&self) -> bool {
        self.answerer.read().is_ok_and(|a| a.is_some())
    }

    pub fn set_availability(&self, source: Arc<dyn AvailabilitySource>) {
        if let Ok(mut slot) = self.availability.write() {
            *slot = Some(source);
        }
    }

    /// `materials_ref` prefixes (`{prefix}:{id}`) whose `thread.ask` this node answers; `model` checks the budget first.
    pub fn register_materials(&self, prefix: &str, resolver: MaterialsResolver, model: bool) {
        if let Ok(mut map) = self.materials.write() {
            map.insert(prefix.to_string(), (resolver, model));
        }
    }

    pub(crate) fn materials_for(&self, materials_ref: Option<&str>) -> Option<(MaterialsResolver, bool)> {
        let (prefix, _) = materials_ref?.split_once(':')?;
        self.materials.read().ok()?.get(prefix).cloned()
    }

    /// Configures the loopback `/mcp/agent` URL exposed to isolated sessions that need scoped tools.
    ///
    /// # Errors
    /// Non-loopback or non-HTTP URLs.
    pub fn set_scoped_mcp_url(&self, url: &str) -> MeshResult<()> {
        let normalized = normalize_scoped_mcp_url(url).map_err(AgentMeshError::Invalid)?;
        if let Ok(mut slot) = self.scoped_mcp_url.write() {
            *slot = Some(normalized);
        }
        Ok(())
    }

    #[must_use]
    pub fn scoped_mcp_url(&self) -> Option<String> {
        self.scoped_mcp_url.read().ok().and_then(|u| u.clone())
    }

    /// Encrypts scoped tokens at rest with the application key, so a restart keeps handing the same token back.
    ///
    /// # Errors
    /// `APP_KEY` is not a usable 32-byte key.
    pub fn set_encrypter(&self, app_key: &str, previous_keys: Option<&str>) -> MeshResult<()> {
        let encrypter = dlabs_crypt::Encrypter::from_env(app_key, previous_keys)
            .map_err(|error| AgentMeshError::Invalid(format!("APP_KEY is not usable: {error}")))?;
        if let Ok(mut slot) = self.encrypter.write() {
            *slot = Arc::new(encrypter);
        }
        Ok(())
    }

    #[must_use]
    pub fn encrypter(&self) -> Arc<dlabs_crypt::Encrypter> {
        self.encrypter.read().map_or_else(|_| Arc::new(ephemeral_encrypter()), |slot| Arc::clone(&slot))
    }

    /// Issues (or reuses and refreshes for 30 minutes) a scoped bearer token bound to one isolated session & call scope.
    ///
    /// # Errors
    /// Database failures.
    pub async fn scoped_token_issue(&self, session_key: &str, call: &ScopedCall) -> MeshResult<String> {
        let now = chrono::Utc::now();
        let now_str = db_time(now);
        let expires = db_time(now + chrono::Duration::minutes(SCOPED_TOKEN_TTL_MINUTES));
        let rows = sqlx::query(
            "SELECT token_hash, token, thread_id, repo_path FROM agent_scoped_tokens
             WHERE session_key = ? AND capability = ? AND sender = ? AND project_key = ? AND expires_at > ?",
        )
        .bind(session_key)
        .bind(&call.capability)
        .bind(&call.sender)
        .bind(call.project.key())
        .bind(&now_str)
        .fetch_all(self.pool.inner())
        .await?;
        let encrypter = self.encrypter();
        for row in rows {
            let thread_id: Option<String> = row.try_get("thread_id").unwrap_or(None);
            let repo_path: Option<String> = row.try_get("repo_path").unwrap_or(None);
            if thread_id != call.thread_id || repo_path != call.repo_path {
                continue;
            }
            let hash: String = row.try_get("token_hash").unwrap_or_default();
            let stored: String = row.try_get("token").unwrap_or_default();
            // A row sealed under a retired key cannot be handed back; replace it instead of failing the ask.
            let Ok(token) = encrypter.decrypt_string(&stored) else {
                sqlx::query("DELETE FROM agent_scoped_tokens WHERE token_hash = ?").bind(&hash).execute(self.pool.inner()).await?;
                continue;
            };
            sqlx::query("UPDATE agent_scoped_tokens SET expires_at = ?, updated_at = ? WHERE token_hash = ?")
                .bind(&expires)
                .bind(&now_str)
                .bind(&hash)
                .execute(self.pool.inner())
                .await?;
            return Ok(token);
        }

        let raw = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let token = raw[..48].to_string();
        let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
        let sealed = encrypter
            .encrypt_string(&token)
            .map_err(|error| AgentMeshError::Invalid(format!("scoped token encryption failed: {error}")))?;
        sqlx::query(
            "INSERT INTO agent_scoped_tokens
             (token_hash, token, session_key, capability, sender, project_key, project_ref, thread_id, repo_path, expires_at, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&token_hash)
        .bind(&sealed)
        .bind(session_key)
        .bind(&call.capability)
        .bind(&call.sender)
        .bind(call.project.key())
        .bind(call.project.to_value().to_string())
        .bind(&call.thread_id)
        .bind(&call.repo_path)
        .bind(&expires)
        .bind(&now_str)
        .bind(&now_str)
        .execute(self.pool.inner())
        .await?;
        Ok(token)
    }

    /// Resolves a bearer token only while unexpired and while the sender still shares the non-private project cleanly.
    ///
    /// # Errors
    /// Database failures.
    pub async fn scoped_token_resolve(&self, token: &str) -> MeshResult<Option<ScopedCall>> {
        if token.is_empty() {
            return Ok(None);
        }
        let hash = hex::encode(Sha256::digest(token.as_bytes()));
        let row = sqlx::query("SELECT capability, sender, project_ref, thread_id, repo_path FROM agent_scoped_tokens WHERE token_hash = ? AND expires_at > ?")
            .bind(&hash)
            .bind(db_now())
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(row) = row else { return Ok(None) };
        let capability: String = row.try_get("capability").unwrap_or_default();
        let sender: String = row.try_get("sender").unwrap_or_default();
        let project_raw: String = row.try_get("project_ref").unwrap_or_default();
        let thread_id: Option<String> = row.try_get("thread_id").unwrap_or(None);
        let repo_path: Option<String> = row.try_get("repo_path").unwrap_or(None);
        let Some(project) = serde_json::from_str::<Value>(&project_raw).ok().and_then(|v| ProjectRef::try_from_value(&v)) else {
            return Ok(None);
        };
        if !self.is_member(&sender, &project).await? || self.is_blocked(&sender) || self.is_private(&project).await? {
            return Ok(None);
        }
        Ok(Some(ScopedCall { capability, sender, project, thread_id, repo_path }))
    }

    /// # Errors
    /// Database failures.
    pub async fn scoped_token_revoke(&self, sender: &str, project: Option<&ProjectRef>) -> MeshResult<u64> {
        let done = match project {
            Some(project) => {
                sqlx::query("DELETE FROM agent_scoped_tokens WHERE sender = ? AND project_key = ?")
                    .bind(sender)
                    .bind(project.key())
                    .execute(self.pool.inner())
                    .await?
            }
            None => sqlx::query("DELETE FROM agent_scoped_tokens WHERE sender = ?").bind(sender).execute(self.pool.inner()).await?,
        };
        Ok(done.rows_affected())
    }

    /// # Errors
    /// Database failures.
    pub async fn scoped_token_revoke_project(&self, project: &ProjectRef) -> MeshResult<u64> {
        Ok(sqlx::query("DELETE FROM agent_scoped_tokens WHERE project_key = ?").bind(project.key()).execute(self.pool.inner()).await?.rows_affected())
    }

    /// # Errors
    /// Database failures.
    pub async fn scoped_token_prune(&self) -> MeshResult<u64> {
        Ok(sqlx::query("DELETE FROM agent_scoped_tokens WHERE expires_at < ?").bind(db_now()).execute(self.pool.inner()).await?.rows_affected())
    }

    /// `ModelAnswers::answer`: a peer's question answered in its isolated session, limited to `scope`.
    ///
    /// # Errors
    /// `AnswererUnavailable` without an answerer or a peer caller (the request waits); `AnswerFailed` for a final failure.
    pub async fn model_answer(&self, call: &AgentCall, scope: &str) -> Result<HandlerOutput, HandlerError> {
        let answerer = self.answerer.read().ok().and_then(|a| a.clone());
        let (Some(answerer), Some(sender), Some(project)) = (answerer, &call.caller.peer, &call.caller.project) else {
            return Err(HandlerError::AnswererUnavailable);
        };
        let has_tools = self.registry.capability(&call.capability).is_some_and(|c| !c.scoped_tools.is_empty());
        let key = session_key(call, has_tools);
        let mut context = json!({ "scope": scope, "capability": call.capability });
        if has_tools {
            let Some(url) = self.scoped_mcp_url() else {
                return Err(HandlerError::Failed("scoped_mcp_url must be configured for scoped agent tools.".into()));
            };
            let repo_path = call.args.get("_repo_path").and_then(Value::as_str).map(str::to_string);
            let scoped = ScopedCall {
                capability: call.capability.clone(),
                sender: sender.clone(),
                project: project.clone(),
                thread_id: call.caller.thread_id.clone(),
                repo_path,
            };
            let token = self.scoped_token_issue(&key, &scoped).await.map_err(|e| HandlerError::Failed(e.to_string()))?;
            context["mcp"] = json!({ "url": url, "token": token });
        }
        match answerer.answer(&key, call.question.as_deref().unwrap_or_default(), &context).await {
            Ok(fields) => Ok(HandlerOutput::Fields(fields)),
            Err(AnswerError::Unavailable) => Err(HandlerError::AnswererUnavailable),
            Err(AnswerError::Failed { reason, cost }) => Err(HandlerError::AnswerFailed { reason, cost }),
        }
    }

    /// The calendar's current busy/focus block from the bound availability source; a failing source counts as none.
    pub async fn calendar_block(&self) -> Value {
        let source = self.availability.read().ok().and_then(|s| s.clone());
        let Some(source) = source else { return Value::Null };
        match source.current_block().await {
            Ok(Some(block)) if matches!(block["state"].as_str(), Some("busy" | "focus")) => {
                json!({ "state": block["state"], "until": block["until"].as_str() })
            }
            Ok(_) => Value::Null,
            Err(error) => {
                tracing::warn!(%error, "agent mesh: availability source failed");
                Value::Null
            }
        }
    }
}
