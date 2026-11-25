//! Session management, scope binding, and turn taint tracking for AiChat.

use chrono::Utc;
use dlabs_plugin_sdk::capabilities::db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiChatSession {
    pub id: String,
    pub claude_session_id: String,
    pub started: bool,
    pub message_count: i64,
    pub total_cost_usd: f64,
    pub last_message_at: Option<String>,
    pub peer_data_at: Option<String>,
    pub scope: Option<Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ScopeBindError {
    Conflict,
    DatabaseError(String),
}

pub struct SessionStore;

impl SessionStore {
    pub fn get_or_create(id: &str) -> Result<AiChatSession, String> {
        let rows = db::query(
            "SELECT id, claude_session_id, started, message_count, total_cost_usd, last_message_at, peer_data_at, scope \
             FROM ai_chat_sessions WHERE id = ?",
            &[id],
        )?;

        if let Some(row) = rows.first() {
            let started_num: i64 = row.get("started").and_then(|s: &str| s.parse().ok()).unwrap_or(0);
            let msg_count: i64 = row.get("message_count").and_then(|s: &str| s.parse().ok()).unwrap_or(0);
            let total_cost: f64 = row.get("total_cost_usd").and_then(|s: &str| s.parse().ok()).unwrap_or(0.0);
            let scope_val = row.get("scope").and_then(|s: &str| serde_json::from_str::<Value>(s).ok());

            return Ok(AiChatSession {
                id: row.get("id").unwrap_or("").to_string(),
                claude_session_id: row.get("claude_session_id").unwrap_or("").to_string(),
                started: started_num != 0,
                message_count: msg_count,
                total_cost_usd: total_cost,
                last_message_at: row.get("last_message_at").map(|s: &str| s.to_string()),
                peer_data_at: row.get("peer_data_at").map(|s: &str| s.to_string()),
                scope: scope_val,
            });
        }

        let claude_session_id = Uuid::new_v4().to_string();
        let now_str = Utc::now().to_rfc3339();

        db::execute(
            "INSERT INTO ai_chat_sessions \
             (id, claude_session_id, started, message_count, total_cost_usd, created_at, updated_at) \
             VALUES (?, ?, 0, 0, 0.0, ?, ?)",
            &[id, &claude_session_id, &now_str, &now_str],
        )?;

        Ok(AiChatSession {
            id: id.to_string(),
            claude_session_id,
            started: false,
            message_count: 0,
            total_cost_usd: 0.0,
            last_message_at: None,
            peer_data_at: None,
            scope: None,
        })
    }

    /// The scope is the session's, fixed at its first scoped send; a request can only repeat it.
    /// Unscoped first -> later scoped is rejected (422).
    /// Scoped first -> later different scope is rejected (422).
    /// Scoped first -> later unscoped keeps pinned scope.
    pub fn bind_scope(session_id: &str, requested: Option<&Value>) -> Result<Option<Value>, ScopeBindError> {
        let session = Self::get_or_create(session_id)
            .map_err(ScopeBindError::DatabaseError)?;

        match (session.scope.as_ref(), requested) {
            // Already scoped session
            (Some(pinned), None) => Ok(Some(pinned.clone())),
            (Some(pinned), Some(req)) => {
                let p_provider = pinned.get("provider").and_then(Value::as_str);
                let r_provider = req.get("provider").and_then(Value::as_str);
                let p_ref = pinned.get("ref");
                let r_ref = req.get("ref");

                if p_provider == r_provider && p_ref == r_ref {
                    Ok(Some(pinned.clone()))
                } else {
                    Err(ScopeBindError::Conflict)
                }
            }
            // Not yet scoped session
            (None, None) => Ok(None),
            (None, Some(req)) => {
                if session.started {
                    // Chat already ran unscoped
                    return Err(ScopeBindError::Conflict);
                }
                let clean_scope = json!({
                    "provider": req.get("provider").and_then(Value::as_str).unwrap_or(""),
                    "ref": req.get("ref").cloned().unwrap_or(Value::Null),
                });
                let scope_str = serde_json::to_string(&clean_scope)
                    .map_err(|e| ScopeBindError::DatabaseError(e.to_string()))?;
                let now_str = Utc::now().to_rfc3339();

                db::execute(
                    "UPDATE ai_chat_sessions SET scope = ?, updated_at = ? WHERE id = ?",
                    &[&scope_str, &now_str, session_id],
                )
                .map_err(ScopeBindError::DatabaseError)?;

                Ok(Some(clean_scope))
            }
        }
    }

    pub fn mark_peer_data(session_id: &str) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();
        db::execute(
            "UPDATE ai_chat_sessions SET peer_data_at = ?, updated_at = ? WHERE id = ?",
            &[&now_str, &now_str, session_id],
        )?;
        Ok(())
    }

    pub fn has_peer_data(session_id: &str) -> bool {
        if session_id.starts_with("p2p-") {
            return false;
        }

        let Ok(rows) = db::query(
            "SELECT peer_data_at FROM ai_chat_sessions WHERE id = ?",
            &[session_id],
        ) else {
            return false;
        };

        rows.first()
            .and_then(|r| r.get("peer_data_at"))
            .is_some()
    }

    pub fn record_turn(
        session_id: &str,
        user_text: &str,
        assistant_reply: &str,
        cost_usd: f64,
    ) -> Result<(), String> {
        let now_str = Utc::now().to_rfc3339();

        // 1. Insert user message
        db::execute(
            "INSERT INTO ai_chat_messages (session_id, role, content, created_at, updated_at) \
             VALUES (?, 'user', ?, ?, ?)",
            &[session_id, user_text, &now_str, &now_str],
        )?;

        // 2. Insert assistant reply
        db::execute(
            "INSERT INTO ai_chat_messages (session_id, role, content, created_at, updated_at) \
             VALUES (?, 'assistant', ?, ?, ?)",
            &[session_id, assistant_reply, &now_str, &now_str],
        )?;

        // 3. Update session
        let cost_str = cost_usd.to_string();
        db::execute(
            "UPDATE ai_chat_sessions \
             SET started = 1, \
                 message_count = message_count + 1, \
                 total_cost_usd = total_cost_usd + ?, \
                 last_message_at = ?, \
                 updated_at = ? \
             WHERE id = ?",
            &[&cost_str, &now_str, &now_str, session_id],
        )?;

        Ok(())
    }
}
