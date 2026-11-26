//! The asking side: requests this node sends to peers (`agent_outbound`), their replies, threads this node opens,
//! and the legacy `dagent` query/reply.

use crate::AgentMesh;
use crate::audit::AuditEntry;
use crate::cards::APP;
use crate::error::{AgentMeshError, MeshResult};
use crate::inbound::{ACTION_REQUEST, ACTION_RESULT, ANSWER, ASK, DATA_MAX_BYTES, DELIVERY_GRACE_HOURS, WAIT_HOURS, result_text};
use crate::project_ref::ProjectRef;
use crate::refusal_reason::RefusalReason;
use crate::registry::AgentResult;
use crate::support::{db_now, db_time, is_corr_id, row_json, truncate, uuid};
use crate::threads::{AgentThread, MAX_TURNS_CAP, MAX_WALL_CAP, TEXT_MAX, THREAD_ASK, THREAD_OPEN};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

pub const ANSWER_STATUSES: [&str; 5] = ["answered", "denied", "unavailable", "pending_approval", "closed"];
pub const ACTION_STATUSES: [&str; 4] = ["done", "rejected", "failed", "unavailable"];
pub const SOURCES_MAX: usize = 20;
pub const SOURCE_MAX_CHARS: usize = 500;
/// How long a legacy `dagent/reply` waits to be picked up.
pub const LEGACY_REPLY_TTL: Duration = Duration::from_secs(30);

fn fields(value: Value) -> Option<Map<String, Value>> {
    value.as_object().cloned()
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        other => other,
    }
}

/// The answer or action result a peer sent, strictly typed; `None` when malformed.
fn reply_result(msg_type: &str, data: &Value) -> Option<Value> {
    if msg_type == ANSWER {
        let text = match data.get("text") {
            None => "",
            Some(v) => v.as_str()?,
        };
        let sources = match data.get("sources") {
            None => Vec::new(),
            Some(v) => v.as_array()?.clone(),
        };
        if sources.len() > SOURCES_MAX || !sources.iter().all(|s| s.as_str().is_some_and(|s| s.chars().count() <= SOURCE_MAX_CHARS)) {
            return None;
        }
        let structured = match data.get("data") {
            None | Some(Value::Null) => Value::Null,
            Some(v @ Value::Object(_)) if v.to_string().len() <= DATA_MAX_BYTES => v.clone(),
            Some(Value::Array(a)) if a.is_empty() => json!([]),
            Some(_) => return None,
        };
        return Some(json!({
            "text": truncate(text, TEXT_MAX),
            "sources": sources,
            "data": structured,
            "thread_id": data.get("thread_id").and_then(Value::as_str),
            "turn": data.get("turn").and_then(Value::as_i64),
        }));
    }
    let summary = match data.get("summary") {
        None => "",
        Some(v) => v.as_str()?,
    };
    let artifacts = match data.get("artifacts") {
        None => json!([]),
        Some(v @ (Value::Object(_) | Value::Array(_))) if v.to_string().len() <= 200_000 => v.clone(),
        Some(_) => return None,
    };
    Some(json!({ "summary": truncate(summary, TEXT_MAX), "artifacts": artifacts }))
}

/// Absolute end of an action request (unix seconds): approval window, async limit, the wait for a model daemon, delivery slack.
#[must_use]
pub fn action_deadline(async_minutes: u32) -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
        + chrono::Duration::days(crate::approvals::EXPIRY_DAYS)
        + chrono::Duration::minutes(i64::from(async_minutes))
        + chrono::Duration::hours(WAIT_HOURS + DELIVERY_GRACE_HOURS)
}

impl AgentMesh {
    /// Asks a peer's read capability; `pending` with the corr_id once sent.
    ///
    /// # Errors
    /// Database failures.
    pub async fn client_ask(
        &self,
        peer: &str,
        capability: &str,
        project: &ProjectRef,
        question: &str,
        args: Map<String, Value>,
        thread: Option<(&str, i64)>,
    ) -> MeshResult<AgentResult> {
        let payload = json!({
            "thread_id": thread.map(|t| t.0), "turn": thread.map(|t| t.1), "capability": capability,
            "project_ref": project.to_value(), "question": truncate(question, TEXT_MAX), "args": Value::Object(args),
        });
        self.client_send("ask", peer, capability, project, payload, thread, capability != THREAD_ASK, None, None).await
    }

    /// Requests a peer's action; `corr_id` lets a package store its own row first and must be unused.
    ///
    /// # Errors
    /// `Invalid` for a malformed or reused `corr_id`; database failures.
    pub async fn client_request_action(
        &self,
        peer: &str,
        capability: &str,
        project: &ProjectRef,
        args: Map<String, Value>,
        thread_id: Option<&str>,
        corr_id: Option<&str>,
    ) -> MeshResult<AgentResult> {
        if let Some(id) = corr_id {
            let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_outbound WHERE corr_id = ?").bind(id).fetch_one(self.pool.inner()).await?;
            if !is_corr_id(id) || used > 0 {
                return Err(AgentMeshError::Invalid("corr_id must be 8-64 letters, digits, or dashes and not used before.".into()));
            }
        }
        let card = self.peer_card_capability(peer, capability).await?;
        let minutes = card
            .as_ref()
            .and_then(|c| c["async_max_minutes"].as_u64())
            .and_then(|m| u32::try_from(m).ok())
            .unwrap_or_else(|| self.registry.default_async_minutes());
        let deadline = action_deadline(minutes);
        let payload = json!({
            "thread_id": thread_id, "capability": capability, "project_ref": project.to_value(),
            "args": Value::Object(args), "deadline": deadline.timestamp(),
        });
        self.client_send("action", peer, capability, project, payload, thread_id.map(|t| (t, 0)), true, corr_id, Some(deadline)).await
    }

    /// One announced capability of a peer.
    ///
    /// # Errors
    /// Database failures.
    pub async fn peer_card_capability(&self, peer: &str, capability: &str) -> MeshResult<Option<Value>> {
        let agent = capability.split('.').next().unwrap_or_default();
        let raw: Option<String> = sqlx::query_scalar("SELECT capabilities FROM agent_peer_cards WHERE endpoint_id = ? AND agent = ?")
            .bind(peer)
            .bind(agent)
            .fetch_optional(self.pool.inner())
            .await?;
        let list: Vec<Value> = raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default();
        Ok(list.into_iter().find(|c| c["id"] == capability))
    }

    #[allow(clippy::too_many_arguments)]
    async fn client_send(
        &self,
        kind: &str,
        peer: &str,
        capability: &str,
        project: &ProjectRef,
        payload: Value,
        thread: Option<(&str, i64)>,
        check_card: bool,
        corr_id: Option<&str>,
        deadline: Option<chrono::DateTime<chrono::Utc>>,
    ) -> MeshResult<AgentResult> {
        let corr_id = corr_id.map_or_else(uuid, str::to_string);
        if peer == self.self_id() {
            let summary = fields(json!({ "summary": "That endpoint is this node; run the local capability instead." }));
            return Ok(AgentResult::new("failed", &corr_id, summary, None));
        }
        if check_card {
            let mode = if kind == "ask" { "read" } else { "action" };
            if !self.peer_card_capability(peer, capability).await?.is_some_and(|c| c["mode"] == mode) {
                return Ok(AgentResult::unavailable(&corr_id));
            }
        }
        let (thread_id, turn) = match thread {
            Some((t, n)) => (Some(t.to_string()), (n > 0).then_some(n)),
            None => (None, None),
        };
        let inserted = sqlx::query(
            "INSERT INTO agent_outbound (corr_id, recipient, kind, capability, project_key, project_ref, thread_id, turn, status, deadline_at,
             created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?)",
        )
        .bind(&corr_id)
        .bind(peer)
        .bind(kind)
        .bind(capability)
        .bind(project.key())
        .bind(project.to_value().to_string())
        .bind(&thread_id)
        .bind(turn)
        .bind(deadline.map(db_time))
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await;
        match inserted {
            Ok(_) => {}
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => return Err(AgentMeshError::Invalid("That corr_id was already used.".into())),
            Err(e) => return Err(e.into()),
        }

        let mut body = json!({ "corr_id": corr_id });
        if let (Some(b), Value::Object(rest)) = (body.as_object_mut(), payload) {
            b.extend(rest);
        }
        let msg_type = if kind == "ask" { ASK } else { ACTION_REQUEST };
        if let Err(error) = self.node.send(peer, APP, msg_type, &format!("{kind}:{corr_id}"), &without_nulls(body)).await {
            tracing::warn!(%error, "agent mesh: request not sent");
            sqlx::query("UPDATE agent_outbound SET status = 'failed', answered_at = ?, updated_at = ? WHERE corr_id = ?")
                .bind(db_now())
                .bind(db_now())
                .bind(&corr_id)
                .execute(self.pool.inner())
                .await?;
            let summary = fields(json!({ "summary": "The local P2P daemon did not accept the message." }));
            return Ok(AgentResult::new("failed", &corr_id, summary, None));
        }
        Ok(AgentResult::new("pending", &corr_id, None, None))
    }

    /// Ends action requests still unanswered at their deadline as `failed` / `expired`, marked `expired_locally`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn client_expire_outbound(&self, limit: i64) -> MeshResult<usize> {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT corr_id FROM agent_outbound WHERE kind = 'action' AND answered_at IS NULL AND deadline_at < ? ORDER BY deadline_at LIMIT ?",
        )
        .bind(db_now())
        .bind(limit)
        .fetch_all(self.pool.inner())
        .await?;
        let mut count = 0;
        for corr_id in rows {
            let claimed = sqlx::query(
                "UPDATE agent_outbound SET status = 'failed', reason = 'expired', expired_locally = 1, answered_at = ?, updated_at = ?
                 WHERE corr_id = ? AND answered_at IS NULL",
            )
            .bind(db_now())
            .bind(db_now())
            .bind(&corr_id)
            .execute(self.pool.inner())
            .await?;
            count += usize::from(claimed.rows_affected() == 1);
        }
        Ok(count)
    }

    /// `agent.answer` / `agent.action_result` for a request this node sent.
    ///
    /// # Errors
    /// Database failures.
    pub async fn handle_reply(&self, sender: &str, msg_type: &str, frame: &Value) -> MeshResult<()> {
        let message_id = frame["id"].as_str().filter(|id| !id.is_empty()).map(|id| format!("{APP}:{id}"));
        let data = frame["payload"].as_str().and_then(|p| serde_json::from_str::<Value>(p).ok()).unwrap_or(Value::Null);
        let allowed: &[&str] = if msg_type == ANSWER { &ANSWER_STATUSES } else { &ACTION_STATUSES };
        let corr_id = data.get("corr_id").and_then(Value::as_str);
        let status = data.get("status").and_then(Value::as_str).filter(|s| allowed.contains(s));
        let reason = match data.get("reason") {
            None | Some(Value::Null) => Some(None),
            Some(v) => v.as_str().and_then(RefusalReason::from_str_lossy).map(Some),
        };
        let result = data.is_object().then(|| reply_result(msg_type, &data)).flatten();
        let (Some(corr_id), Some(status), Some(reason), Some(result)) = (corr_id, status, reason, result) else {
            return self.reply_drop(sender, "malformed", message_id).await;
        };
        let reason = reason.map(RefusalReason::as_str);

        let guard = self.outbound_lock.lock().await;
        let row = sqlx::query("SELECT * FROM agent_outbound WHERE corr_id = ?").bind(corr_id).fetch_optional(self.pool.inner()).await?;
        let Some(row) = row.as_ref().map(|r| row_json(r, &["project_ref"], &[], &["expired_locally"])) else {
            drop(guard);
            return self.reply_drop(sender, "unmatched", message_id).await;
        };
        if row["recipient"] != sender {
            drop(guard);
            return self.reply_drop(sender, "unmatched", message_id).await;
        }
        let kind = row["kind"].as_str().unwrap_or_default();
        let outcome = if !row["answered_at"].is_null() {
            if row["expired_locally"] == true && kind == "action" && msg_type == ACTION_RESULT && status != "pending_approval" {
                self.outbound_finish(corr_id, status, reason, &result, true).await?;
                "late"
            } else {
                "duplicate"
            }
        } else {
            let expected = if status == "pending_approval" || msg_type == ACTION_RESULT { "action" } else { "ask" };
            if kind != expected {
                "unmatched"
            } else if status == "pending_approval" {
                sqlx::query("UPDATE agent_outbound SET status = ?, updated_at = ? WHERE corr_id = ?")
                    .bind(status)
                    .bind(db_now())
                    .bind(corr_id)
                    .execute(self.pool.inner())
                    .await?;
                "progress"
            } else {
                self.outbound_finish(corr_id, status, reason, &result, false).await?;
                "final"
            }
        };
        drop(guard);

        match outcome {
            "unmatched" => self.reply_drop(sender, "unmatched", message_id).await?,
            "late" => {
                self.audit_record(AuditEntry {
                    corr_id: Some(corr_id.to_string()),
                    message_id,
                    reason: reason.map(str::to_string),
                    summary: Some(format!("Result arrived after the local deadline: {status}")),
                    ..AuditEntry::new(sender, "action", "late_result")
                })
                .await?;
            }
            _ => {}
        }
        if matches!(outcome, "final" | "late") {
            self.record_thread_reply(&row, sender, status, reason, &result).await?;
            self.node.broadcast("agent-mesh", "agent-mesh.result", &json!({ "corr_id": corr_id, "status": status })).await;
        }
        Ok(())
    }

    async fn outbound_finish(&self, corr_id: &str, status: &str, reason: Option<&str>, result: &Value, late: bool) -> MeshResult<()> {
        let sql = if late {
            "UPDATE agent_outbound SET status = ?, reason = ?, result = ?, answered_at = ?, expired_locally = 0, updated_at = ? WHERE corr_id = ?"
        } else {
            "UPDATE agent_outbound SET status = ?, reason = ?, result = ?, answered_at = ?, updated_at = ? WHERE corr_id = ?"
        };
        sqlx::query(sql)
            .bind(status)
            .bind(reason)
            .bind(result.to_string())
            .bind(db_now())
            .bind(db_now())
            .bind(corr_id)
            .execute(self.pool.inner())
            .await?;
        Ok(())
    }

    /// `RecordThreadReply`: an answer to a thread turn is recorded on the thread, a `closed` closes it.
    async fn record_thread_reply(&self, row: &Map<String, Value>, from: &str, status: &str, reason: Option<&str>, result: &Value) -> MeshResult<()> {
        let (Some(thread_id), Some(turn)) = (row["thread_id"].as_str(), row["turn"].as_i64()) else { return Ok(()) };
        let Some(thread) = self.thread_for_sender(thread_id, from).await? else { return Ok(()) };
        let capability = row["capability"].as_str();
        let text = result_text(result.as_object(), "text");
        self.thread_record_turn(thread.id, turn, from, "in", capability, status, Some(&text)).await?;
        if status == "closed" && thread.state != "closed" {
            sqlx::query("UPDATE agent_threads SET state = 'closed', close_reason = ?, updated_at = ? WHERE id = ?")
                .bind(reason.unwrap_or("policy"))
                .bind(db_now())
                .bind(thread.id)
                .execute(self.pool.inner())
                .await?;
        }
        Ok(())
    }

    async fn reply_drop(&self, sender: &str, cause: &str, message_id: Option<String>) -> MeshResult<()> {
        if !self.limits.audit_drop(sender) {
            return Ok(());
        }
        self.audit_record(AuditEntry { summary: Some(cause.to_string()), message_id, ..AuditEntry::new(&truncate(sender, 64), "reply", "dropped") })
            .await?;
        Ok(())
    }

    /// Requests this node sent, newest first: the given corr_ids, else the latest `limit`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn outbound_by_ids(&self, corr_ids: &[String], limit: i64) -> MeshResult<Vec<Value>> {
        let rows = if corr_ids.is_empty() {
            sqlx::query("SELECT * FROM agent_outbound ORDER BY created_at DESC, corr_id DESC LIMIT ?")
                .bind(limit.clamp(1, 200))
                .fetch_all(self.pool.inner())
                .await?
        } else {
            let marks = vec!["?"; corr_ids.len().min(50)].join(", ");
            let sql = format!("SELECT * FROM agent_outbound WHERE corr_id IN ({marks}) ORDER BY created_at DESC, corr_id DESC");
            let mut query = sqlx::query(&sql);
            for id in corr_ids.iter().take(50) {
                query = query.bind(id);
            }
            query.fetch_all(self.pool.inner()).await?
        };
        Ok(rows.iter().map(|r| Value::Object(row_json(r, &["project_ref", "result"], &["answered_at", "deadline_at"], &["expired_locally"]))).collect())
    }

    // ---- threads this node opens ----

    /// Opens a thread from this node and sends `agent.thread_open` to every participant endpoint.
    ///
    /// # Errors
    /// `Invalid` for bad participants or caps, or a project this node is not a member of.
    pub async fn thread_open(&self, project: &ProjectRef, participants: &Value, topic: &str, caps: &Value, materials_ref: Option<&str>) -> MeshResult<AgentThread> {
        let me = self.self_id();
        let participants = crate::threads::normalize_participants(Some(participants));
        let caps = caps
            .as_object()
            .and_then(|c| Some((c.get("max_turns")?.as_i64()?, c.get("max_wall_s")?.as_i64()?)))
            .filter(|(t, w)| (1..=MAX_TURNS_CAP).contains(t) && (1..=MAX_WALL_CAP).contains(w));
        let (Some(participants), Some((max_turns, max_wall))) = (participants, caps) else {
            return Err(AgentMeshError::Invalid("The thread needs valid participants, caps, and a shared project.".into()));
        };
        if !self.is_member(&me, project).await? {
            return Err(AgentMeshError::Invalid("The thread needs valid participants, caps, and a shared project.".into()));
        }
        let thread_id = uuid();
        let topic = truncate(topic, 200);
        let materials = materials_ref.map(|m| truncate(m, 200));
        let inserted = sqlx::query(
            "INSERT INTO agent_threads (thread_id, role, opener, project_key, project_ref, participants, topic, max_turns, max_wall_s,
             materials_ref, state, created_at, updated_at) VALUES (?, 'opener', ?, ?, ?, ?, ?, ?, ?, ?, 'live', ?, ?)",
        )
        .bind(&thread_id)
        .bind(&me)
        .bind(project.key())
        .bind(project.to_value().to_string())
        .bind(json!(participants).to_string())
        .bind(&topic)
        .bind(max_turns)
        .bind(max_wall)
        .bind(&materials)
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        let thread = self
            .thread_find(inserted.last_insert_rowid())
            .await?
            .ok_or_else(|| AgentMeshError::Invalid("The thread was not stored.".into()))?;

        let payload = without_nulls(json!({
            "thread_id": thread_id, "project_ref": project.to_value(), "participants": participants, "topic": topic,
            "caps": { "max_turns": max_turns, "max_wall_s": max_wall }, "materials_ref": materials,
        }));
        for endpoint in thread.participant_endpoints().into_iter().filter(|e| *e != me) {
            if let Err(error) = self.node.send(&endpoint, APP, THREAD_OPEN, &format!("thread_open:{thread_id}"), &payload).await {
                tracing::debug!(%error, "agent mesh: thread open not sent");
            }
        }
        Ok(thread)
    }

    /// The opener's next turn; `closed` locally when the thread is closed or out of turns.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_ask(&self, thread_id: &str, peer: &str, capability: &str, question: &str, args: Map<String, Value>) -> MeshResult<AgentResult> {
        let row = sqlx::query("SELECT * FROM agent_threads WHERE thread_id = ? AND role = 'opener' LIMIT 1")
            .bind(thread_id)
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(thread) = row.as_ref().map(AgentThread::from_row).filter(|t| t.state != "closed") else {
            return Ok(AgentResult::new("closed", &uuid(), None, None));
        };
        if let Some(reason) = self.thread_cap_reason(&thread) {
            self.thread_close(&thread, reason).await?;
            return Ok(AgentResult::new("closed", &uuid(), None, None));
        }
        let Some(project) = thread.project() else { return Ok(AgentResult::new("closed", &uuid(), None, None)) };
        let turn = thread.turns + 1;
        let result = self.client_ask(peer, capability, &project, question, args, Some((&thread.thread_id, turn))).await?;
        if result.status == "pending" {
            sqlx::query("UPDATE agent_threads SET turns = ?, first_turn_at = COALESCE(first_turn_at, ?), updated_at = ? WHERE id = ?")
                .bind(turn)
                .bind(db_now())
                .bind(db_now())
                .bind(thread.id)
                .execute(self.pool.inner())
                .await?;
            self.thread_record_turn(thread.id, turn, peer, "out", Some(capability), "pending", Some(question)).await?;
        }
        Ok(result)
    }

    /// On a participant's node: asks the opener back with `thread.ask` in the thread with local id `id`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_ask_opener(&self, id: i64, question: &str, args: Map<String, Value>) -> MeshResult<AgentResult> {
        let Some(thread) = self.thread_find(id).await?.filter(|t| t.role == "participant" && t.state == "live") else {
            return Ok(AgentResult::new("closed", &uuid(), None, None));
        };
        if let Some(reason) = self.thread_cap_reason(&thread) {
            self.thread_close(&thread, reason).await?;
            return Ok(AgentResult::new("closed", &uuid(), None, None));
        }
        let Some(project) = thread.project() else { return Ok(AgentResult::new("closed", &uuid(), None, None)) };
        let last: Option<i64> = sqlx::query_scalar("SELECT MAX(turn) FROM agent_thread_turns WHERE agent_thread_id = ? AND direction = 'out'")
            .bind(thread.id)
            .fetch_one(self.pool.inner())
            .await?;
        let turn = last.unwrap_or(0) + 1;
        let result = self.client_ask(&thread.opener, THREAD_ASK, &project, question, args, Some((&thread.thread_id, turn))).await?;
        if result.status == "pending" {
            self.thread_record_turn(thread.id, turn, &thread.opener, "out", Some(THREAD_ASK), "pending", Some(question)).await?;
        }
        Ok(result)
    }

    // ---- legacy `dagent/query` ----

    /// Sends a legacy query and waits for its `dagent/reply` up to `timeout`; `None` on timeout or a send failure.
    pub async fn legacy_ask(&self, peer: &str, question: &str, timeout: Duration) -> Option<String> {
        let me = self.self_id();
        let id = format!("{me}:{}", chrono::Utc::now().timestamp_millis());
        let notified = self.legacy_notify.notified();
        tokio::pin!(notified);
        if let Err(error) = self.node.send(peer, APP, "query", &id, &json!({ "question": question, "from": me })).await {
            tracing::warn!(%error, "agent mesh: legacy query not sent");
            return None;
        }
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            notified.as_mut().enable();
            if let Some(answer) = self.take_legacy_reply(&id) {
                return Some(answer);
            }
            if tokio::time::timeout_at(deadline, notified.as_mut()).await.is_err() {
                return self.take_legacy_reply(&id);
            }
            notified.set(self.legacy_notify.notified());
        }
    }

    fn take_legacy_reply(&self, id: &str) -> Option<String> {
        let mut replies = self.legacy_replies.lock().ok()?;
        replies.retain(|_, (_, at)| at.elapsed() < LEGACY_REPLY_TTL);
        replies.remove(id).map(|(answer, _)| answer)
    }

    /// `CaptureAgentReply`: keeps a `dagent/reply` for 30 seconds under the query id it answers.
    pub(crate) fn capture_legacy_reply(&self, frame: &Value) {
        let data = frame["payload"].as_str().and_then(|p| serde_json::from_str::<Value>(p).ok()).unwrap_or(Value::Null);
        let id = data["in_reply_to"].as_str().unwrap_or_default();
        if id.is_empty() {
            return;
        }
        let answer = data["answer"].as_str().unwrap_or_default().to_string();
        if let Ok(mut replies) = self.legacy_replies.lock() {
            replies.insert(id.to_string(), (answer, Instant::now()));
        }
        self.legacy_notify.notify_waiters();
    }

    /// The gate of an inbound legacy query (`HandleAgentQuery`): the refusal for `sender`, audited as `legacy_query` /
    /// `denied` under `dagent:{message_id}`; `None` to answer it.
    ///
    /// # Errors
    /// Database failures while auditing.
    pub async fn legacy_query_gate(&self, sender: &str, message_id: Option<&str>) -> MeshResult<Option<RefusalReason>> {
        let Some(reason) = self.decide_legacy(sender) else { return Ok(None) };
        self.audit_refusal(AuditEntry {
            reason: Some(reason.as_str().to_string()),
            message_id: message_id.filter(|id| !id.is_empty()).map(|id| format!("{APP}:{}", truncate(id, 200))),
            ..AuditEntry::new(sender, "legacy_query", "denied")
        })
        .await?;
        Ok(Some(reason))
    }

    /// Answers a legacy query from `asker` with `dagent/reply` (`P2pAgentService::respondTo`).
    ///
    /// # Errors
    /// The node could not queue the reply.
    pub async fn legacy_reply(&self, asker: &str, in_reply_to: &str, answer: &str) -> Result<(), String> {
        let id = format!("{}:{}", self.self_id(), chrono::Utc::now().timestamp_millis());
        self.node.send(asker, APP, "reply", &id, &json!({ "in_reply_to": in_reply_to, "answer": answer })).await
    }
}
