//! Peer requests (`agent.ask`, `agent.action_request`) on the answering node: parse, policy, answer or queue, reply.

use crate::AgentMesh;
use crate::audit::{AuditCompletion, AuditEntry};
use crate::cards::APP;
use crate::error::MeshResult;
use crate::policy::{PolicyDecision, PolicyRequest, args_hash};
use crate::project_ref::ProjectRef;
use crate::refusal_reason::RefusalReason;
use crate::registry::{ASYNC_MAX_MINUTES, AgentResult, Caller};
use crate::support::{db_now, db_time, is_corr_id, parse_db_time, row_json, truncate};
use crate::threads::{AgentThread, TEXT_MAX, THREAD_ASK};
use serde_json::{Map, Value, json};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

pub const ASK: &str = "agent.ask";
pub const ANSWER: &str = "agent.answer";
pub const ACTION_REQUEST: &str = "agent.action_request";
pub const ACTION_RESULT: &str = "agent.action_result";
pub const RESERVED_ARG_PREFIX: &str = "_";
pub const QUESTION_MAX: usize = 4000;
pub const ARGS_MAX_BYTES: usize = 64_000;
pub const FAILED_ATTEMPTS: i64 = 3;
pub const WAIT_ATTEMPTS: i64 = 60;
pub const WAIT_HOURS: i64 = 6;
pub const CLOCK_SKEW_SECONDS: i64 = 300;
pub const DELIVERY_GRACE_HOURS: i64 = 24;
pub const NO_TEXT: &str = "The capability returned no text.";
pub const DATA_MAX_BYTES: usize = 64_000;

/// One stored peer request.
#[derive(Debug, Clone, PartialEq)]
pub struct InboundRow {
    pub id: i64,
    pub sender: String,
    pub corr_id: String,
    pub kind: String,
    pub capability: String,
    pub project_ref: Value,
    pub thread_id: Option<String>,
    pub agent_thread_id: Option<i64>,
    pub turn: Option<i64>,
    pub question: Option<String>,
    pub args: Map<String, Value>,
    pub args_hash: String,
    pub repo_path: Option<String>,
    pub state: String,
    pub reply: Option<Value>,
    pub attempts: i64,
    pub waiting_since: Option<String>,
    pub deadline_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

impl InboundRow {
    pub(crate) fn from_row(row: &SqliteRow) -> Self {
        let json = |name: &str| row.try_get::<String, _>(name).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        Self {
            id: row.try_get("id").unwrap_or(0),
            sender: row.try_get("sender").unwrap_or_default(),
            corr_id: row.try_get("corr_id").unwrap_or_default(),
            kind: row.try_get("kind").unwrap_or_default(),
            capability: row.try_get("capability").unwrap_or_default(),
            project_ref: json("project_ref").unwrap_or(Value::Null),
            thread_id: row.try_get("thread_id").unwrap_or(None),
            agent_thread_id: row.try_get("agent_thread_id").unwrap_or(None),
            turn: row.try_get("turn").unwrap_or(None),
            question: row.try_get("question").unwrap_or(None),
            args: json("args").and_then(|v| v.as_object().cloned()).unwrap_or_default(),
            args_hash: row.try_get("args_hash").unwrap_or_default(),
            repo_path: row.try_get("repo_path").unwrap_or(None),
            state: row.try_get("state").unwrap_or_default(),
            reply: json("reply"),
            attempts: row.try_get("attempts").unwrap_or(0),
            waiting_since: row.try_get("waiting_since").unwrap_or(None),
            deadline_at: row.try_get("deadline_at").unwrap_or(None),
            created_at: row.try_get("created_at").unwrap_or(None),
            updated_at: row.try_get("updated_at").unwrap_or(None),
        }
    }

    #[must_use]
    pub fn project(&self) -> Option<ProjectRef> {
        ProjectRef::try_from_value(&self.project_ref)
    }

    /// The asker stops waiting at the `deadline` it sent, so nothing may start or keep running past it.
    #[must_use]
    pub fn past_deadline(&self) -> bool {
        self.deadline_at.as_deref().and_then(parse_db_time).is_some_and(|d| d < chrono::Utc::now())
    }
}

struct Parsed {
    corr_id: String,
    capability: String,
    project: ProjectRef,
    question: Option<String>,
    args: Map<String, Value>,
    thread_id: Option<String>,
    turn: Option<i64>,
    deadline: Option<i64>,
    expired: bool,
}

/// A real string up to `TEXT_MAX`, else the fixed no-text line.
#[must_use]
pub fn result_text(result: Option<&Map<String, Value>>, key: &str) -> String {
    result.and_then(|r| r.get(key)).and_then(Value::as_str).map_or_else(|| NO_TEXT.to_string(), |s| truncate(s, TEXT_MAX))
}

#[must_use]
pub fn result_strings(result: Option<&Map<String, Value>>, key: &str) -> Vec<String> {
    result
        .and_then(|r| r.get(key))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| truncate(s, 500))
        .take(20)
        .collect()
}

#[must_use]
pub fn result_cost(result: Option<&Map<String, Value>>) -> f64 {
    result.and_then(|r| r.get("cost")).and_then(Value::as_f64).map_or(0.0, |c| c.max(0.0))
}

/// Structured `data` for an `agent.answer`: a JSON object of at most 64 KB.
#[must_use]
pub fn result_data(result: Option<&Map<String, Value>>) -> Option<Value> {
    let data = result?.get("data")?;
    let ok = match data {
        Value::Object(_) => true,
        Value::Array(a) => a.is_empty(),
        _ => false,
    };
    (ok && data.to_string().len() <= DATA_MAX_BYTES).then(|| data.clone())
}

#[must_use]
pub fn result_artifacts(result: Option<&Map<String, Value>>) -> Value {
    match result.and_then(|r| r.get("artifacts")) {
        Some(a @ (Value::Object(_) | Value::Array(_))) if a.to_string().len() <= 200_000 => a.clone(),
        _ => json!({}),
    }
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        other => other,
    }
}

fn deadline_in_range(deadline: i64) -> bool {
    let max = chrono::Utc::now().timestamp()
        + 86400 * crate::approvals::EXPIRY_DAYS
        + 60 * i64::from(ASYNC_MAX_MINUTES)
        + 3600 * (WAIT_HOURS + DELIVERY_GRACE_HOURS)
        + CLOCK_SKEW_SECONDS;
    (1..=max).contains(&deadline)
}

fn parse(kind: &str, data: &Value) -> Option<Parsed> {
    let obj = data.as_object()?;
    let corr_id = obj.get("corr_id")?.as_str().filter(|c| is_corr_id(c))?.to_string();
    let capability = obj.get("capability")?.as_str().filter(|c| c.len() <= 128)?.to_string();
    let project = ProjectRef::try_from_value(obj.get("project_ref")?)?;
    let args = match obj.get("args") {
        None => Map::new(),
        Some(Value::Object(m)) => m.clone(),
        Some(Value::Array(a)) if a.is_empty() => Map::new(),
        Some(_) => return None,
    };
    let thread_id = match obj.get("thread_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if is_corr_id(t) => Some(t.clone()),
        Some(_) => return None,
    };
    let turn = match obj.get("turn") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_i64().filter(|t| *t >= 1)?),
    };
    let deadline = if kind == "action" {
        match obj.get("deadline") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_i64().filter(|d| deadline_in_range(*d))?),
        }
    } else {
        None
    };
    let question = if kind == "ask" { Some(obj.get("question")?.as_str()?.to_string()) } else { None };
    if kind == "ask" && thread_id.is_some() && turn.is_none() {
        return None;
    }
    if Value::Object(args.clone()).to_string().len() > ARGS_MAX_BYTES {
        return None;
    }
    let args: Map<String, Value> = args.into_iter().filter(|(k, _)| !k.starts_with(RESERVED_ARG_PREFIX)).collect();
    let expired = deadline.is_some_and(|d| d < chrono::Utc::now().timestamp() - CLOCK_SKEW_SECONDS);
    Some(Parsed {
        corr_id,
        capability,
        project,
        question: question.map(|q| truncate(&q, QUESTION_MAX)),
        args,
        thread_id,
        turn,
        deadline,
        expired,
    })
}

impl AgentMesh {
    pub(crate) async fn inbound_find(&self, sender: &str, corr_id: &str) -> MeshResult<Option<InboundRow>> {
        let row = sqlx::query("SELECT * FROM agent_inbound WHERE sender = ? AND corr_id = ?")
            .bind(sender)
            .bind(corr_id)
            .fetch_optional(self.pool.inner())
            .await?;
        Ok(row.as_ref().map(InboundRow::from_row))
    }

    pub(crate) async fn inbound_by_id(&self, id: i64) -> MeshResult<Option<InboundRow>> {
        let row = sqlx::query("SELECT * FROM agent_inbound WHERE id = ?").bind(id).fetch_optional(self.pool.inner()).await?;
        Ok(row.as_ref().map(InboundRow::from_row))
    }

    pub(crate) async fn inbound_set_state(&self, id: i64, state: &str, reason: Option<&str>) -> MeshResult<()> {
        sqlx::query("UPDATE agent_inbound SET state = ?, reason = ?, updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(reason)
            .bind(db_now())
            .bind(id)
            .execute(self.pool.inner())
            .await?;
        Ok(())
    }

    /// Moves a row from `from` to `to` atomically; true when this call won.
    pub(crate) async fn inbound_claim(&self, id: i64, from: &str, to: &str) -> MeshResult<bool> {
        let done = sqlx::query("UPDATE agent_inbound SET state = ?, updated_at = ? WHERE id = ? AND state = ?")
            .bind(to)
            .bind(db_now())
            .bind(id)
            .bind(from)
            .execute(self.pool.inner())
            .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Back to the model queue: one more attempt, waiting since the first.
    pub(crate) async fn inbound_requeue(&self, row: &InboundRow, state: &str) -> MeshResult<()> {
        sqlx::query("UPDATE agent_inbound SET state = ?, attempts = attempts + 1, waiting_since = COALESCE(waiting_since, ?), updated_at = ? WHERE id = ?")
            .bind(state)
            .bind(db_now())
            .bind(db_now())
            .bind(row.id)
            .execute(self.pool.inner())
            .await?;
        Ok(())
    }

    // ---- replies: stored on the row so a redelivered request gets the same reply again ----

    /// # Errors
    /// Database failures.
    pub async fn reply_send(&self, row: &InboundRow, msg_type: &str, reply: Value) -> MeshResult<bool> {
        let mut payload = json!({ "corr_id": row.corr_id, "thread_id": row.thread_id, "turn": row.turn });
        if let (Some(p), Value::Object(fields)) = (payload.as_object_mut(), reply) {
            p.extend(fields);
        }
        let payload = without_nulls(payload);
        let stored = json!({ "type": msg_type, "payload": payload });
        sqlx::query("UPDATE agent_inbound SET reply = ?, reply_sent_at = NULL, updated_at = ? WHERE id = ?")
            .bind(stored.to_string())
            .bind(db_now())
            .bind(row.id)
            .execute(self.pool.inner())
            .await?;
        let mut fresh = row.clone();
        fresh.reply = Some(stored);
        self.reply_resend(&fresh).await
    }

    /// A reply for a request refused before any row was stored.
    pub async fn reply_without_row(&self, recipient: &str, msg_type: &str, corr_id: &str, payload: Value) {
        let mut body = json!({ "corr_id": corr_id });
        if let (Some(b), Value::Object(fields)) = (body.as_object_mut(), payload) {
            b.extend(fields);
        }
        let id = format!("{msg_type}:{corr_id}:{}", body["status"].as_str().unwrap_or_default());
        if let Err(error) = self.node.send(recipient, APP, msg_type, &id, &body).await {
            tracing::debug!(%error, "agent mesh: reply not sent");
        }
    }

    /// # Errors
    /// Database failures.
    pub async fn reply_resend(&self, row: &InboundRow) -> MeshResult<bool> {
        let Some(reply) = &row.reply else { return Ok(false) };
        let (Some(msg_type), Some(status)) = (reply["type"].as_str(), reply["payload"]["status"].as_str()) else { return Ok(false) };
        let id = format!("{msg_type}:{}:{status}", row.corr_id);
        match self.node.send(&row.sender, APP, msg_type, &id, &reply["payload"]).await {
            Ok(()) => {
                sqlx::query("UPDATE agent_inbound SET reply_sent_at = ?, updated_at = ? WHERE id = ?")
                    .bind(db_now())
                    .bind(db_now())
                    .bind(row.id)
                    .execute(self.pool.inner())
                    .await?;
                Ok(true)
            }
            Err(error) => {
                tracing::debug!(%error, "agent mesh: reply not sent; the sweeper resends it");
                Ok(false)
            }
        }
    }

    // ---- inbound requests ----

    /// Handles one `agent.ask` / `agent.action_request` frame with a verified `sender`.
    ///
    /// # Errors
    /// Database failures and an unreadable contact directory (the frame is replayed).
    pub async fn handle_request(&self, frame: &Value) -> MeshResult<()> {
        let Some(sender) = frame["sender"].as_str().filter(|s| ProjectRef::is_endpoint_id(s)) else { return Ok(()) };
        let kind = if frame["msg_type"] == ASK { "ask" } else { "action" };
        let message_id = frame["id"].as_str().filter(|id| !id.is_empty()).map(|id| format!("{APP}:{id}"));
        let data = frame["payload"].as_str().and_then(|p| serde_json::from_str::<Value>(p).ok()).unwrap_or(Value::Null);
        let Some(mut request) = parse(kind, &data) else {
            return self.audit_drop(sender, kind, "malformed", message_id, "dropped").await;
        };
        if !self.is_known(sender).await? {
            return self.audit_drop(sender, kind, "unknown_sender", message_id, "denied").await;
        }
        if let Some(existing) = self.inbound_find(sender, &request.corr_id).await? {
            self.reply_resend(&existing).await?;
            return Ok(());
        }

        let refusal_entry = |reason: RefusalReason, decision: &str| AuditEntry {
            project: Some(request.project.clone()),
            thread_id: request.thread_id.clone(),
            corr_id: Some(request.corr_id.clone()),
            message_id: message_id.clone(),
            capability: Some(request.capability.clone()),
            reason: Some(reason.as_str().to_string()),
            ..AuditEntry::new(sender, kind, decision)
        };
        if let Some(early) = self.preflight(sender) {
            self.audit_refusal(refusal_entry(early, if kind == "ask" { "denied" } else { "rejected" })).await?;
            let (msg_type, payload) = if kind == "ask" {
                (ANSWER, json!({ "status": "denied", "reason": early.as_str(), "text": "" }))
            } else {
                (ACTION_RESULT, json!({ "status": "rejected", "reason": early.as_str(), "summary": "" }))
            };
            self.reply_without_row(sender, msg_type, &request.corr_id, payload).await;
            return Ok(());
        }
        // the asker has already given up: say so instead of dropping, after the block and rate checks
        if request.expired {
            self.audit_refusal(refusal_entry(RefusalReason::Expired, "rejected")).await?;
            let payload = json!({ "status": "rejected", "reason": RefusalReason::Expired.as_str(), "summary": "" });
            self.reply_without_row(sender, ACTION_RESULT, &request.corr_id, payload).await;
            return Ok(());
        }

        let mut verdict = "answer";
        let mut thread: Option<AgentThread> = None;
        if let Some(thread_id) = request.thread_id.clone() {
            let (v, t) = self.thread_admit_turn(sender, &thread_id, request.turn, &request.project, kind).await?;
            verdict = v;
            thread = t;
            if matches!(verdict, "not_participant" | "wrong_project" | "stale_turn") {
                return self.audit_drop(sender, kind, verdict, message_id, "denied").await;
            }
            if verdict == "no_thread" {
                request.thread_id = None;
                request.turn = None;
            }
            if verdict == "held" {
                let member = PolicyRequest::new(sender, kind, request.project.clone(), &request.capability);
                if self.decide_member(&member).await?.is_some() {
                    verdict = "answer";
                } else if let Some(t) = &thread {
                    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_inbound WHERE agent_thread_id = ? AND sender = ? AND state = 'held'")
                        .bind(t.id)
                        .bind(sender)
                        .fetch_one(self.pool.inner())
                        .await?;
                    if held > 0 {
                        return self.audit_drop(sender, kind, "held_limit", message_id, "denied").await;
                    }
                }
            }
        }
        if request.capability == THREAD_ASK && (request.thread_id.is_none() || kind != "ask") {
            return self.audit_drop(sender, kind, "thread_ask_without_thread", message_id, "dropped").await;
        }

        let deadline = request.deadline.and_then(|d| chrono::DateTime::from_timestamp(d, 0)).map(db_time);
        let inserted = sqlx::query(
            "INSERT INTO agent_inbound (sender, corr_id, kind, capability, project_key, project_ref, thread_id, agent_thread_id, turn,
             question, args, args_hash, deadline_at, state, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(sender)
        .bind(&request.corr_id)
        .bind(kind)
        .bind(&request.capability)
        .bind(request.project.key())
        .bind(request.project.to_value().to_string())
        .bind(&request.thread_id)
        .bind(request.thread_id.as_ref().and(thread.as_ref().map(|t| t.id)))
        .bind(request.turn)
        .bind(&request.question)
        .bind(Value::Object(request.args.clone()).to_string())
        .bind(args_hash(&request.args))
        .bind(deadline)
        .bind(if verdict == "held" { "held" } else { "received" })
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await;
        let id = match inserted {
            Ok(done) => done.last_insert_rowid(),
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let Some(row) = self.inbound_by_id(id).await? else { return Ok(()) };

        if verdict == "closed" {
            return self.reply_closed(&row, None).await;
        }
        if verdict != "held" {
            self.process(&row, message_id).await?;
        }
        Ok(())
    }

    async fn audit_drop(&self, sender: &str, kind: &str, cause: &str, message_id: Option<String>, decision: &str) -> MeshResult<()> {
        if !self.limits.audit_drop(sender) {
            return Ok(());
        }
        self.audit_record(AuditEntry { summary: Some(cause.to_string()), message_id, ..AuditEntry::new(sender, kind, decision) }).await?;
        Ok(())
    }

    /// Answers one turn held while its thread waited for an approval; caps are checked again first.
    ///
    /// # Errors
    /// Database failures.
    pub async fn release_held(&self, thread_id: i64) -> MeshResult<bool> {
        let Some(thread) = self.thread_find(thread_id).await?.filter(|t| t.state == "live") else { return Ok(false) };
        if let Some(reason) = self.thread_cap_reason(&thread) {
            self.thread_close(&thread, reason).await?;
            return Ok(false);
        }
        let row = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'held' AND agent_thread_id = ? ORDER BY id LIMIT 1")
            .bind(thread.id)
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(row) = row.as_ref().map(InboundRow::from_row) else { return Ok(false) };
        if !self.inbound_claim(row.id, "held", "received").await? {
            return Ok(false);
        }
        if let Some(fresh) = self.inbound_by_id(row.id).await? {
            Box::pin(self.process(&fresh, None)).await?;
        }
        Ok(true)
    }

    /// Sweeper step: one held turn per live thread, and every held turn of a closed thread answered `closed`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn sweep_held(&self) -> MeshResult<usize> {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT DISTINCT agent_thread_id FROM agent_inbound WHERE state = 'held' AND agent_thread_id IS NOT NULL")
            .fetch_all(self.pool.inner())
            .await?;
        let mut count = 0;
        for id in ids {
            let Some(thread) = self.thread_find(id).await? else { continue };
            if thread.state == "closed" {
                count += self.close_held(&thread).await?;
            } else if self.release_held(thread.id).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Answers every turn the thread still held with `closed` (reason only for `rate`/`budget`).
    ///
    /// # Errors
    /// Database failures.
    pub async fn close_held(&self, thread: &AgentThread) -> MeshResult<usize> {
        let reason = thread.close_reason.as_deref().filter(|r| matches!(*r, "rate" | "budget"));
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'held' AND agent_thread_id = ?")
            .bind(thread.id)
            .fetch_all(self.pool.inner())
            .await?;
        let mut count = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            if self.inbound_claim(row.id, "held", "closed").await? {
                self.reply_send(&row, ANSWER, without_nulls(json!({ "status": "closed", "reason": reason, "text": "" }))).await?;
                count += 1;
            }
        }
        Ok(count)
    }

    async fn process(&self, row: &InboundRow, message_id: Option<String>) -> MeshResult<()> {
        let Some(project) = row.project() else { return Ok(()) };
        let request = PolicyRequest::new(&row.sender, &row.kind, project.clone(), &row.capability)
            .with_args(row.args.clone())
            .with_thread(row.thread_id.clone());
        let decision = if row.capability == THREAD_ASK {
            match self.decide_member(&request).await? {
                None => PolicyDecision::allow(None),
                Some(reason) => PolicyDecision::refuse(reason),
            }
        } else {
            self.decide(&request).await?
        };

        let decision_label = match decision.outcome {
            "allow" => "allowed",
            "queue" => "queued",
            "unavailable" => "unavailable",
            _ if row.kind == "ask" => "denied",
            _ => "rejected",
        };
        let entry = AuditEntry {
            project: Some(project),
            thread_id: row.thread_id.clone(),
            corr_id: Some(row.corr_id.clone()),
            message_id,
            capability: Some(row.capability.clone()),
            reason: decision.reason.map(|r| r.as_str().to_string()),
            ..AuditEntry::new(&row.sender, &row.kind, decision_label)
        };
        if decision.outcome == "refuse" {
            sqlx::query("UPDATE agent_inbound SET question = NULL, args = '[]', updated_at = ? WHERE id = ?")
                .bind(db_now())
                .bind(row.id)
                .execute(self.pool.inner())
                .await?;
            self.audit_refusal(entry).await?;
        } else {
            let input = if row.kind == "ask" { row.question.clone().map(Value::String) } else { Some(Value::Object(row.args.clone())) };
            self.audit_record(AuditEntry { input, ..entry }).await?;
        }
        self.apply(row, &decision).await
    }

    async fn apply(&self, row: &InboundRow, decision: &PolicyDecision) -> MeshResult<()> {
        let is_ask = row.kind == "ask";
        let msg_type = if is_ask { ANSWER } else { ACTION_RESULT };
        if decision.outcome == "unavailable" {
            self.inbound_set_state(row.id, "unavailable", None).await?;
            let reply = if is_ask { json!({ "status": "unavailable", "text": "" }) } else { json!({ "status": "unavailable", "summary": "" }) };
            self.reply_send(row, msg_type, reply).await?;
            return Ok(());
        }
        if let Some(reason) = decision.reason {
            if row.thread_id.is_some() && matches!(reason, RefusalReason::Rate | RefusalReason::Budget) {
                return self.reply_closed(row, Some(reason)).await;
            }
            let status = if is_ask { "denied" } else { "rejected" };
            self.inbound_set_state(row.id, status, Some(reason.as_str())).await?;
            let reply = if is_ask {
                json!({ "status": status, "reason": reason.as_str(), "text": "" })
            } else {
                json!({ "status": status, "reason": reason.as_str(), "summary": "" })
            };
            self.reply_send(row, msg_type, reply).await?;
            return Ok(());
        }

        sqlx::query("UPDATE agent_inbound SET repo_path = ?, updated_at = ? WHERE id = ?")
            .bind(&decision.repo_path)
            .bind(db_now())
            .bind(row.id)
            .execute(self.pool.inner())
            .await?;
        let mut row = row.clone();
        row.repo_path.clone_from(&decision.repo_path);

        if decision.outcome == "queue" {
            self.inbound_set_state(row.id, "pending_approval", None).await?;
            if let Some(thread_id) = &row.thread_id
                && let Some(thread) = self.thread_for_sender(thread_id, &row.sender).await?
            {
                self.thread_set_waiting(&thread, true).await?;
            }
            self.reply_send(&row, ANSWER, json!({ "status": "pending_approval", "text": "" })).await?;
            self.node.broadcast("agent-mesh", "agent-mesh.inbox-changed", &json!({ "what": "approval" })).await;
            return Ok(());
        }
        self.answer(&row).await
    }

    /// Runs an allowed read; a model read waits in the queue while no answerer is bound.
    ///
    /// # Errors
    /// Database failures.
    pub async fn answer(&self, row: &InboundRow) -> MeshResult<()> {
        if row.capability == THREAD_ASK {
            return self.answer_thread_ask(row).await;
        }
        let Some(capability) = self.registry.capability(&row.capability) else {
            self.inbound_set_state(row.id, "unavailable", None).await?;
            self.reply_send(row, ANSWER, json!({ "status": "unavailable", "text": "" })).await?;
            return Ok(());
        };
        if capability.model && !self.has_answerer() {
            sqlx::query("UPDATE agent_inbound SET state = 'queued_model', waiting_since = COALESCE(waiting_since, ?), updated_at = ? WHERE id = ?")
                .bind(db_now())
                .bind(db_now())
                .bind(row.id)
                .execute(self.pool.inner())
                .await?;
            return Ok(());
        }
        if capability.model && self.budget_exhausted() {
            if row.thread_id.is_some() {
                return self.reply_closed(row, Some(RefusalReason::Budget)).await;
            }
            self.inbound_set_state(row.id, "denied", Some(RefusalReason::Budget.as_str())).await?;
            self.reply_send(row, ANSWER, json!({ "status": "denied", "reason": "budget", "text": "" })).await?;
            return Ok(());
        }
        match self.registry.invoke(&self.pool, &row.capability, self.args_for(row), self.caller_for(row), Some(&row.corr_id), row.question.clone()).await? {
            Ok(result) => self.finish_read(row, &result).await,
            Err(_) => self.inbound_requeue(row, "queued_model").await,
        }
    }

    /// `thread.ask` is answered on the opener's node by the resolver of its materials, under the opener's budget.
    async fn answer_thread_ask(&self, row: &InboundRow) -> MeshResult<()> {
        let thread = match &row.thread_id {
            Some(thread_id) => self.thread_for_sender(thread_id, &row.sender).await?,
            None => None,
        };
        let entry = thread.as_ref().filter(|t| t.role == "opener").and_then(|t| self.materials_for(t.materials_ref.as_deref()));
        let (Some(thread), Some((resolver, model))) = (thread, entry) else {
            self.inbound_set_state(row.id, "unavailable", None).await?;
            self.reply_send(row, ANSWER, json!({ "status": "unavailable", "text": "" })).await?;
            return Ok(());
        };
        let mut refusal = match row.project() {
            Some(project) => self.standing(&PolicyRequest::new(&row.sender, "ask", project, THREAD_ASK), crate::registry::Mode::Read).await?,
            None => Some(RefusalReason::NotMember),
        };
        if refusal.is_none() && model && self.budget_exhausted() {
            refusal = Some(RefusalReason::Budget);
        }
        if let Some(reason) = refusal {
            if reason == RefusalReason::Budget {
                return self.reply_closed(row, Some(reason)).await;
            }
            sqlx::query("UPDATE agent_inbound SET state = 'denied', reason = ?, question = NULL, args = '[]', updated_at = ? WHERE id = ?")
                .bind(reason.as_str())
                .bind(db_now())
                .bind(row.id)
                .execute(self.pool.inner())
                .await?;
            self.reply_send(row, ANSWER, json!({ "status": "denied", "reason": reason.as_str(), "text": "" })).await?;
            return Ok(());
        }
        let result = match resolver(thread, row.question.clone().unwrap_or_default()).await {
            Ok(fields) => AgentResult::new("answered", &row.corr_id, Some(fields), None),
            Err(crate::registry::HandlerError::AnswererUnavailable) => return self.inbound_requeue(row, "queued_model").await,
            Err(error) => {
                tracing::warn!(?error, "agent mesh: thread materials failed");
                AgentResult::new("failed", &row.corr_id, None, None)
            }
        };
        self.finish_read(row, &result).await
    }

    /// Retries model reads that waited for the answerer.
    ///
    /// # Errors
    /// Database failures.
    pub async fn retry_queued(&self, limit: i64) -> MeshResult<usize> {
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'queued_model' ORDER BY id LIMIT ?")
            .bind(limit)
            .fetch_all(self.pool.inner())
            .await?;
        let mut done = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            if !self.inbound_claim(row.id, "queued_model", "answering").await? {
                continue;
            }
            if let Some(fresh) = self.inbound_by_id(row.id).await? {
                self.answer(&fresh).await?;
            }
            if self.inbound_by_id(row.id).await?.is_some_and(|r| r.state != "queued_model") {
                done += 1;
            }
        }
        Ok(done)
    }

    /// Ends model reads that waited too long for the answerer as `unavailable`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn expire_waiting_reads(&self, limit: i64) -> MeshResult<usize> {
        let since = db_time(chrono::Utc::now() - chrono::Duration::hours(WAIT_HOURS));
        let rows = sqlx::query(
            "SELECT * FROM agent_inbound WHERE state = 'queued_model' AND (attempts >= ? OR waiting_since < ?) ORDER BY id LIMIT ?",
        )
        .bind(WAIT_ATTEMPTS)
        .bind(since)
        .bind(limit)
        .fetch_all(self.pool.inner())
        .await?;
        let mut done = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            if self.inbound_claim(row.id, "queued_model", "answering").await?
                && let Some(fresh) = self.inbound_by_id(row.id).await?
            {
                self.finish_read(&fresh, &AgentResult::unavailable(&fresh.corr_id)).await?;
                done += 1;
            }
        }
        Ok(done)
    }

    pub(crate) async fn reply_closed(&self, row: &InboundRow, reason: Option<RefusalReason>) -> MeshResult<()> {
        self.inbound_set_state(row.id, "closed", reason.map(RefusalReason::as_str)).await?;
        if let (Some(reason), Some(thread_id)) = (reason, &row.thread_id)
            && let Some(thread) = self.thread_for_sender(thread_id, &row.sender).await?
        {
            self.thread_close(&thread, reason.as_str()).await?;
        }
        let is_ask = row.kind == "ask";
        let mut reply = json!({ "status": if is_ask { "closed" } else { "rejected" }, "reason": reason.map(RefusalReason::as_str) });
        reply[if is_ask { "text" } else { "summary" }] = json!("");
        self.reply_send(row, if is_ask { ANSWER } else { ACTION_RESULT }, without_nulls(reply)).await?;
        Ok(())
    }

    async fn finish_read(&self, row: &InboundRow, result: &AgentResult) -> MeshResult<()> {
        let fields = result.result.as_ref();
        let is_final = fields.and_then(|r| r.get("final")) == Some(&Value::Bool(true));
        if result.status == "pending" || (result.status == "failed" && !is_final && row.attempts + 1 < FAILED_ATTEMPTS) {
            return self.inbound_requeue(row, "queued_model").await;
        }

        let status = if matches!(result.status.as_str(), "answered" | "denied" | "unavailable") { result.status.as_str() } else { "unavailable" };
        let text = result_text(fields, "text");
        self.inbound_set_state(row.id, status, result.reason.map(RefusalReason::as_str)).await?;
        self.audit_complete(
            &row.sender,
            &row.corr_id,
            AuditCompletion {
                result: Some(status.to_string()),
                summary: Some(truncate(&text, 500)),
                tools: Some(result_strings(fields, "tools")),
                cost: Some(result_cost(fields)),
                ..AuditCompletion::default()
            },
        )
        .await?;
        let model_free = self.registry.capability(&row.capability).is_some_and(|c| !c.model);
        let sources = result_strings(fields, "sources");
        let data = if model_free && status == "answered" { result_data(fields) } else { None };
        let reply = without_nulls(json!({
            "status": status,
            "reason": result.reason.map(RefusalReason::as_str),
            "text": text,
            "sources": sources,
            "data": data,
        }));
        self.reply_send(row, ANSWER, reply).await?;
        if let (Some(thread_id), Some(turn)) = (&row.thread_id, row.turn)
            && let Some(thread) = self.thread_for_sender(thread_id, &row.sender).await?
        {
            self.thread_turn_answered(&thread, turn, &row.sender, &row.capability, status, &text).await?;
        }
        Ok(())
    }

    /// The stored args for a handler: an ask never carries `repo`; a bound repo arrives as `_repo_path`.
    #[must_use]
    pub fn args_for(&self, row: &InboundRow) -> Map<String, Value> {
        let mut args = row.args.clone();
        if row.kind == "ask" {
            args.remove("repo");
        }
        if let Some(path) = &row.repo_path {
            args.insert("_repo_path".into(), json!(path));
        }
        args
    }

    #[must_use]
    pub fn caller_for(&self, row: &InboundRow) -> Caller {
        row.project().map_or_else(Caller::owner, |p| Caller::peer(&row.sender, p, row.thread_id.clone()))
    }

    /// Requests waiting for the owner, oldest first, as the approval queue lists them.
    ///
    /// # Errors
    /// Database failures.
    pub async fn queue_pending(&self) -> MeshResult<Vec<Value>> {
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'pending_approval' ORDER BY created_at, id")
            .fetch_all(self.pool.inner())
            .await?;
        Ok(rows
            .iter()
            .map(|r| {
                let m = row_json(r, &["project_ref", "args"], &[], &[]);
                json!({
                    "sender": m["sender"], "corr_id": m["corr_id"], "thread_id": m["thread_id"], "project_ref": m["project_ref"],
                    "capability": m["capability"], "args": m["args"], "created_at": m["created_at"],
                })
            })
            .collect())
    }

    /// What this node asked peers, newest first; `before` is the last corr_id of the previous page.
    /// `None` when the cursor is unknown.
    ///
    /// # Errors
    /// Database failures.
    pub async fn outbound_requests(&self, limit: i64, thread_id: Option<&str>, before: Option<&str>) -> MeshResult<Option<Vec<Value>>> {
        let mut sql = String::from("SELECT * FROM agent_outbound WHERE 1 = 1");
        let mut binds: Vec<String> = Vec::new();
        if let Some(thread_id) = thread_id.filter(|t| !t.is_empty()) {
            sql.push_str(" AND thread_id = ?");
            binds.push(thread_id.to_string());
        }
        if let Some(before) = before {
            let cursor: Option<(Option<String>, String)> = sqlx::query_as("SELECT created_at, corr_id FROM agent_outbound WHERE corr_id = ?")
                .bind(before)
                .fetch_optional(self.pool.inner())
                .await?;
            let Some((created_at, corr_id)) = cursor else { return Ok(None) };
            let created_at = created_at.unwrap_or_default();
            sql.push_str(" AND (created_at < ? OR (created_at = ? AND corr_id < ?))");
            binds.extend([created_at.clone(), created_at, corr_id]);
        }
        sql.push_str(" ORDER BY created_at DESC, corr_id DESC LIMIT ?");
        let mut query = sqlx::query(&sql);
        for b in binds {
            query = query.bind(b);
        }
        let rows = query.bind(limit.clamp(1, 200)).fetch_all(self.pool.inner()).await?;
        Ok(Some(
            rows.iter()
                .map(|r| {
                    let m = row_json(r, &["project_ref", "result"], &["answered_at"], &[]);
                    json!({
                        "corr_id": m["corr_id"], "peer": m["recipient"], "kind": m["kind"], "capability": m["capability"],
                        "project_ref": m["project_ref"], "thread_id": m["thread_id"], "turn": m["turn"], "status": m["status"],
                        "reason": m["reason"], "result": m["result"], "created_at": m["created_at"], "answered_at": m["answered_at"],
                    })
                })
                .collect(),
        ))
    }

    /// Replies stored but not sent (the node was down); resent oldest first.
    ///
    /// # Errors
    /// Database failures.
    pub async fn resend_unsent(&self, limit: i64) -> MeshResult<usize> {
        let minute_ago = db_time(chrono::Utc::now() - chrono::Duration::minutes(1));
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE reply IS NOT NULL AND reply_sent_at IS NULL AND updated_at < ? ORDER BY id LIMIT ?")
            .bind(minute_ago)
            .bind(limit)
            .fetch_all(self.pool.inner())
            .await?;
        let mut sent = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            if self.reply_resend(&row).await? {
                sent += 1;
            }
        }
        Ok(sent)
    }
}
