//! Local, never-synced record of every agent request from a peer, read by the owner's assistant.

use crate::AgentMesh;
use crate::error::MeshResult;
use crate::project_ref::ProjectRef;
use crate::support::{db_now, db_time, row_json, truncate};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const INPUT_MAX: usize = 4000;

/// One audit row; `(sender, message_id)` (message_id = mailbox `{app}:{id}`) makes a redelivered message land once.
#[derive(Debug, Clone, Default)]
pub struct AuditEntry {
    pub sender: String,
    pub kind: String,
    pub decision: String,
    pub project: Option<ProjectRef>,
    pub thread_id: Option<String>,
    pub corr_id: Option<String>,
    pub message_id: Option<String>,
    pub capability: Option<String>,
    pub input: Option<Value>,
    pub reason: Option<String>,
    pub summary: Option<String>,
    pub tools: Option<Vec<String>>,
    pub cost: f64,
}

impl AuditEntry {
    #[must_use]
    pub fn new(sender: &str, kind: &str, decision: &str) -> Self {
        Self { sender: sender.to_string(), kind: kind.to_string(), decision: decision.to_string(), ..Self::default() }
    }
}

/// Later stages of a logged request; the policy `decision` and `reason` stay as first written.
#[derive(Debug, Clone, Default)]
pub struct AuditCompletion {
    pub owner_decision: Option<String>,
    pub result: Option<String>,
    pub summary: Option<String>,
    pub tools: Option<Vec<String>>,
    pub cost: Option<f64>,
}

impl AgentMesh {
    /// Stores one entry; `None` when the same `(sender, message_id)` was already recorded.
    ///
    /// # Errors
    /// Database failures other than the duplicate.
    pub async fn audit_record(&self, entry: AuditEntry) -> MeshResult<Option<i64>> {
        let input = entry.input.map(|v| match v {
            Value::String(s) => truncate(&s, INPUT_MAX),
            other => truncate(&other.to_string(), INPUT_MAX),
        });
        let project = entry.project.as_ref();
        let inserted = sqlx::query(
            "INSERT INTO agent_audit_log (at, sender, project_key, project_provider, project_uid, project_creator, thread_id, corr_id,
             message_id, kind, capability, input, decision, reason, summary, tools, cost)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(db_now())
        .bind(&entry.sender)
        .bind(project.map(ProjectRef::key))
        .bind(project.map(|p| p.provider.clone()))
        .bind(project.map(|p| p.uid.clone()))
        .bind(project.map(|p| p.creator.clone()))
        .bind(&entry.thread_id)
        .bind(&entry.corr_id)
        .bind(&entry.message_id)
        .bind(&entry.kind)
        .bind(&entry.capability)
        .bind(input)
        .bind(&entry.decision)
        .bind(&entry.reason)
        .bind(&entry.summary)
        .bind(entry.tools.map(|t| json!(t).to_string()))
        .bind(entry.cost)
        .execute(self.pool.inner())
        .await;
        match inserted {
            Ok(done) => Ok(Some(done.last_insert_rowid())),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Adds the later stages to the newest entry of `(sender, corr_id)`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn audit_complete(&self, sender: &str, corr_id: &str, changes: AuditCompletion) -> MeshResult<()> {
        let id: Option<i64> = sqlx::query_scalar("SELECT id FROM agent_audit_log WHERE sender = ? AND corr_id = ? ORDER BY id DESC LIMIT 1")
            .bind(sender)
            .bind(corr_id)
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(id) = id else { return Ok(()) };
        sqlx::query(
            "UPDATE agent_audit_log SET owner_decision = COALESCE(?, owner_decision), result = COALESCE(?, result),
             summary = COALESCE(?, summary), tools = COALESCE(?, tools), cost = COALESCE(?, cost) WHERE id = ?",
        )
        .bind(changes.owner_decision)
        .bind(changes.result)
        .bind(changes.summary)
        .bind(changes.tools.map(|t| json!(t).to_string()))
        .bind(changes.cost)
        .bind(id)
        .execute(self.pool.inner())
        .await?;
        Ok(())
    }

    /// Retention: entries older than `days`, then the oldest beyond `max_rows`; entries with an owner decision are kept.
    ///
    /// # Errors
    /// Database failures.
    pub async fn audit_prune(&self, days: i64, max_rows: i64) -> MeshResult<u64> {
        let cutoff = db_time(chrono::Utc::now() - chrono::Duration::days(days));
        let mut deleted = sqlx::query("DELETE FROM agent_audit_log WHERE owner_decision IS NULL AND at < ?")
            .bind(cutoff)
            .execute(self.pool.inner())
            .await?
            .rows_affected();
        let id: Option<i64> =
            sqlx::query_scalar("SELECT id FROM agent_audit_log WHERE owner_decision IS NULL ORDER BY id DESC LIMIT 1 OFFSET ?")
                .bind(max_rows)
                .fetch_optional(self.pool.inner())
                .await?;
        if let Some(id) = id {
            deleted += sqlx::query("DELETE FROM agent_audit_log WHERE owner_decision IS NULL AND id <= ?")
                .bind(id)
                .execute(self.pool.inner())
                .await?
                .rows_affected();
        }
        Ok(deleted)
    }

    /// Newest first, filtered by exact `sender`, `capability`, `decision`, `thread_id`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn audit_recent(&self, filters: &HashMap<String, String>, limit: i64) -> MeshResult<Vec<Value>> {
        let mut sql = String::from("SELECT * FROM agent_audit_log WHERE 1 = 1");
        let mut binds = Vec::new();
        for field in ["sender", "capability", "decision", "thread_id"] {
            if let Some(value) = filters.get(field).filter(|v| !v.is_empty()) {
                sql.push_str(&format!(" AND {field} = ?"));
                binds.push(value.clone());
            }
        }
        sql.push_str(" ORDER BY at DESC, id DESC LIMIT ?");
        let mut query = sqlx::query(&sql);
        for value in binds {
            query = query.bind(value);
        }
        let rows = query.bind(limit).fetch_all(self.pool.inner()).await?;
        Ok(rows
            .iter()
            .map(|row| {
                let mut entry = row_json(row, &["tools"], &["at"], &[]);
                if let Some(cost) = entry.get("cost").and_then(Value::as_f64) {
                    entry.insert("cost".into(), json!(cost));
                }
                Value::Object(entry)
            })
            .collect())
    }
}
