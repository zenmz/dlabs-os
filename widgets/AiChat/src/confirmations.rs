//! Agent mesh tool action confirmations management.

use chrono::Utc;
use dlabs_plugin_sdk::capabilities::db;
use serde_json::{Value, json};

pub struct ConfirmationsStore;

impl ConfirmationsStore {
    pub fn list_pending() -> Result<Vec<Value>, String> {
        let rows = db::query(
            "SELECT id, kind, target, peer, capability, project_ref, args, question, thread_id, summary, status, corr_id, result, created_at \
             FROM ai_chat_agent_confirmations \
             WHERE status = 'pending' \
             ORDER BY created_at ASC",
            &[],
        )?;

        let mut list = Vec::new();
        for r in rows {
            list.push(json!({
                "id": r.get("id").unwrap_or(""),
                "kind": r.get("kind").unwrap_or("action"),
                "target": r.get("target").unwrap_or(""),
                "peer": r.get("peer"),
                "capability": r.get("capability").unwrap_or(""),
                "project_ref": r.get("project_ref").and_then(|s| serde_json::from_str::<Value>(s).ok()),
                "args": r.get("args").and_then(|s| serde_json::from_str::<Value>(s).ok()).unwrap_or(json!({})),
                "question": r.get("question"),
                "thread_id": r.get("thread_id"),
                "summary": r.get("summary").unwrap_or(""),
                "status": r.get("status").unwrap_or("pending"),
                "corr_id": r.get("corr_id"),
                "result": r.get("result").and_then(|s| serde_json::from_str::<Value>(s).ok()),
                "created_at": r.get("created_at"),
            }));
        }

        Ok(list)
    }

    pub fn approve(id: &str) -> Result<Option<Value>, String> {
        let now_str = Utc::now().to_rfc3339();
        let rows = db::query(
            "SELECT id, kind, target, peer, capability, project_ref, args, question, thread_id, summary, status, corr_id, result, created_at \
             FROM ai_chat_agent_confirmations \
             WHERE id = ? AND status = 'pending'",
            &[id],
        )?;

        if rows.is_empty() {
            return Ok(None);
        }

        db::execute(
            "UPDATE ai_chat_agent_confirmations \
             SET status = 'approved', decided_at = ?, updated_at = ? \
             WHERE id = ?",
            &[&now_str, &now_str, id],
        )?;

        let mut val = json!({
            "id": id,
            "status": "approved",
            "decided_at": now_str,
        });

        if let Some(r) = rows.first() {
            val["kind"] = json!(r.get("kind").unwrap_or("action"));
            val["summary"] = json!(r.get("summary").unwrap_or(""));
        }

        Ok(Some(val))
    }

    pub fn reject(id: &str) -> Result<Option<Value>, String> {
        let now_str = Utc::now().to_rfc3339();
        let rows = db::query(
            "SELECT id, kind, target, peer, capability, project_ref, args, question, thread_id, summary, status, corr_id, result, created_at \
             FROM ai_chat_agent_confirmations \
             WHERE id = ? AND status = 'pending'",
            &[id],
        )?;

        if rows.is_empty() {
            return Ok(None);
        }

        db::execute(
            "UPDATE ai_chat_agent_confirmations \
             SET status = 'rejected', decided_at = ?, updated_at = ? \
             WHERE id = ?",
            &[&now_str, &now_str, id],
        )?;

        let mut val = json!({
            "id": id,
            "status": "rejected",
            "decided_at": now_str,
        });

        if let Some(r) = rows.first() {
            val["kind"] = json!(r.get("kind").unwrap_or("action"));
            val["summary"] = json!(r.get("summary").unwrap_or(""));
        }

        Ok(Some(val))
    }
}
