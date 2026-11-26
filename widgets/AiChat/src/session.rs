//! `ai_chat_sessions` rows: the daemon key, the provider a chat is locked to, scope binding and peer-data taint.

use crate::host::host;
use crate::support::now_ts;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

const COLUMNS: &str = "json_object('id', id, 'agent_session_id', agent_session_id, 'provider', provider, \
    'provider_session_id', provider_session_id, 'started', started, 'message_count', message_count, \
    'total_cost_usd', total_cost_usd, 'last_message_at', last_message_at, 'peer_data_at', peer_data_at, 'scope', scope) AS j";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiChatSession {
    pub id: String,
    pub agent_session_id: String,
    pub provider: String,
    pub provider_session_id: Option<String>,
    pub started: bool,
    pub message_count: i64,
    pub total_cost_usd: f64,
    pub last_message_at: Option<String>,
    pub peer_data_at: Option<String>,
    pub scope: Option<Value>,
}

impl AiChatSession {
    fn from_row(row: &Value) -> Self {
        let s = |k: &str| row.get(k).and_then(Value::as_str).map(str::to_string);
        Self {
            id: s("id").unwrap_or_default(),
            agent_session_id: s("agent_session_id").unwrap_or_default(),
            provider: s("provider").unwrap_or_else(|| "claude".into()),
            provider_session_id: s("provider_session_id").filter(|h| !h.is_empty()),
            started: row.get("started").and_then(Value::as_i64).unwrap_or(0) != 0,
            message_count: row.get("message_count").and_then(Value::as_i64).unwrap_or(0),
            total_cost_usd: row.get("total_cost_usd").and_then(Value::as_f64).unwrap_or(0.0),
            last_message_at: s("last_message_at"),
            peer_data_at: s("peer_data_at"),
            scope: s("scope").and_then(|raw| serde_json::from_str(&raw).ok()),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ScopeBindError {
    Conflict,
    DatabaseError(String),
}

pub struct SessionStore;

impl SessionStore {
    pub fn find(id: &str) -> Result<Option<AiChatSession>, String> {
        let rows = host().db_query(&format!("SELECT {COLUMNS} FROM ai_chat_sessions WHERE id = ?"), &[id])?;
        Ok(rows.first().map(AiChatSession::from_row))
    }

    /// The row, created with a fresh daemon key on `provider` when missing.
    pub fn first_or_create(id: &str, provider: &str) -> Result<AiChatSession, String> {
        if let Some(found) = Self::find(id)? {
            return Ok(found);
        }
        let now = now_ts();
        host().db_execute(
            "INSERT INTO ai_chat_sessions (id, agent_session_id, provider, started, message_count, total_cost_usd, created_at, updated_at) \
             VALUES (?, ?, ?, 0, 0, 0, ?, ?)",
            &[id, &Uuid::new_v4().to_string(), provider, &now, &now],
        )?;
        Self::find(id)?.ok_or_else(|| "session vanished".to_string())
    }

    /// A chat that never ran follows the provider it is asked for; a fresh key too, the old one may still be live in aichatd.
    pub fn move_to_provider(id: &str, provider: &str) -> Result<AiChatSession, String> {
        host().db_execute(
            "UPDATE ai_chat_sessions SET provider = ?, provider_session_id = NULL, agent_session_id = ?, updated_at = ? WHERE id = ?",
            &[provider, &Uuid::new_v4().to_string(), &now_ts(), id],
        )?;
        Self::find(id)?.ok_or_else(|| "session vanished".to_string())
    }

    /// A new, unstarted conversation under the same id (DChat replies carry their own transcript).
    pub fn renew(id: &str, provider: &str) -> Result<AiChatSession, String> {
        Self::first_or_create(id, provider)?;
        host().db_execute(
            "UPDATE ai_chat_sessions SET agent_session_id = ?, started = 0, provider = ?, provider_session_id = NULL, updated_at = ? WHERE id = ?",
            &[&Uuid::new_v4().to_string(), provider, &now_ts(), id],
        )?;
        Self::find(id)?.ok_or_else(|| "session vanished".to_string())
    }

    /// One successful turn: counters, cost and the provider's resume handle.
    pub fn record_usage(session: &AiChatSession, cost_usd: f64, resume_handle: Option<&str>) -> Result<(), String> {
        let now = now_ts();
        let handle = resume_handle.filter(|h| !h.is_empty()).map(str::to_string).or_else(|| session.provider_session_id.clone());
        host().db_execute(
            "UPDATE ai_chat_sessions SET started = 1, message_count = message_count + 1, total_cost_usd = total_cost_usd + ?, \
             last_message_at = ?, provider_session_id = ?, updated_at = ? WHERE id = ?",
            &[&cost_usd.to_string(), &now, handle.as_deref().unwrap_or(""), &now, &session.id],
        )?;
        Ok(())
    }

    /// Best-effort: a logging failure must not fail an already successful reply.
    pub fn log_turn(session_id: &str, user_text: &str, reply: &str) {
        let now = now_ts();
        let h = host();
        for (role, content) in [("user", user_text), ("assistant", reply)] {
            if let Err(e) = h.db_execute(
                "INSERT INTO ai_chat_messages (session_id, role, content, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
                &[session_id, role, content, &now, &now],
            ) {
                h.log_error(&format!("ai-chat: turn not logged: {e}"));
            }
        }
    }

    /// The scope is the session's, fixed at its first scoped send; a request can only repeat it.
    /// Unscoped first -> later scoped is rejected; scoped first -> another scope is rejected; scoped first -> unscoped keeps it.
    pub fn bind_scope(session_id: &str, requested: Option<&Value>, owner_provider: &str) -> Result<Option<Value>, ScopeBindError> {
        let session = Self::find(session_id).map_err(ScopeBindError::DatabaseError)?;
        match (session.as_ref().and_then(|s| s.scope.clone()), requested) {
            (Some(pinned), None) => Ok(Some(pinned)),
            (Some(pinned), Some(req)) => {
                let same = pinned.get("provider") == req.get("provider") && pinned.get("ref") == req.get("ref");
                if same { Ok(Some(pinned)) } else { Err(ScopeBindError::Conflict) }
            }
            (None, None) => Ok(None),
            (None, Some(req)) => {
                if session.as_ref().is_some_and(|s| s.started || s.message_count > 0) {
                    return Err(ScopeBindError::Conflict);
                }
                let clean = json!({
                    "provider": req.get("provider").and_then(Value::as_str).unwrap_or(""),
                    "ref": req.get("ref").cloned().unwrap_or(Value::Null),
                });
                Self::first_or_create(session_id, owner_provider).map_err(ScopeBindError::DatabaseError)?;
                host()
                    .db_execute(
                        "UPDATE ai_chat_sessions SET scope = ?, updated_at = ? WHERE id = ?",
                        &[&clean.to_string(), &now_ts(), session_id],
                    )
                    .map_err(ScopeBindError::DatabaseError)?;
                Ok(Some(clean))
            }
        }
    }

    pub fn mark_peer_data(session_id: &str) -> Result<(), String> {
        let now = now_ts();
        host().db_execute(
            "UPDATE ai_chat_sessions SET peer_data_at = COALESCE(peer_data_at, ?), updated_at = ? WHERE id = ?",
            &[&now, &now, session_id],
        )?;
        Ok(())
    }

    pub fn has_peer_data(session_id: &str) -> bool {
        if session_id.starts_with("p2p-") {
            return false;
        }
        Self::find(session_id).ok().flatten().is_some_and(|s| s.peer_data_at.is_some())
    }
}
