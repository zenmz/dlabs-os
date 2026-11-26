//! Peer actions waiting for the owner; approval re-checks membership and runs through a one-shot token.

use crate::AgentMesh;
use crate::audit::AuditCompletion;
use crate::error::MeshResult;
use crate::inbound::{ACTION_RESULT, InboundRow, WAIT_ATTEMPTS, WAIT_HOURS, result_artifacts, result_cost, result_strings, result_text};
use crate::policy::PolicyRequest;
use crate::refusal_reason::RefusalReason;
use crate::registry::{AgentResult, Mode};
use crate::support::{db_now, db_time, parse_db_time, truncate};
use crate::threads::TEXT_MAX;
use serde_json::{Map, Value, json};

pub const EXPIRY_DAYS: i64 = 7;

/// `{status, reason?}` as the approve/reject endpoints return it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub status: String,
    pub reason: Option<RefusalReason>,
}

impl Outcome {
    fn new(status: &str, reason: Option<RefusalReason>) -> Self {
        Self { status: status.to_string(), reason }
    }

    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut out = json!({ "status": self.status });
        if let Some(reason) = self.reason {
            out["reason"] = json!(reason.as_str());
        }
        out
    }
}

impl AgentMesh {
    /// # Errors
    /// Database failures.
    pub async fn approve(&self, sender: &str, corr_id: &str) -> MeshResult<Outcome> {
        let Some(row) = self.claim(sender, corr_id).await? else { return Ok(Outcome::new("not_pending", None)) };
        if row.past_deadline() {
            return self.finish(&row, "rejected", Some(RefusalReason::Expired), Some("approved"), None).await;
        }
        if self.is_blocked(sender) {
            return self.finish(&row, "rejected", Some(RefusalReason::Blocked), Some("approved"), None).await;
        }
        let Some(project) = row.project() else {
            return self.finish(&row, "rejected", Some(RefusalReason::NotMember), Some("approved"), None).await;
        };
        if !self.is_member(sender, &project).await? {
            return self.finish(&row, "rejected", Some(RefusalReason::NotMember), Some("approved"), None).await;
        }
        let request = PolicyRequest::new(sender, "action", project.clone(), &row.capability)
            .with_args(row.args.clone())
            .with_thread(row.thread_id.clone());
        if let Some(reason) = self.standing(&request, Mode::Action).await? {
            return self.finish(&row, "rejected", Some(reason), Some("approved"), None).await;
        }
        let mut row = row;
        if self.gates.is_repo_scoped(&row.capability) {
            if row.args.contains_key("repo") && !self.repo_matches(&project, row.args.get("repo")).await? {
                return self.finish(&row, "rejected", Some(RefusalReason::RepoMismatch), Some("approved"), None).await;
            }
            let Some(path) = self.repo_bound(&project).await? else {
                return self.finish(&row, "rejected", Some(RefusalReason::RepoUnlinked), Some("approved"), None).await;
            };
            sqlx::query("UPDATE agent_inbound SET repo_path = ?, updated_at = ? WHERE id = ?")
                .bind(&path)
                .bind(db_now())
                .bind(row.id)
                .execute(self.pool.inner())
                .await?;
            row.repo_path = Some(path);
        }

        let token = self.token_issue(sender, corr_id, &row.capability, &row.args_hash).await?;
        if !self.token_consume(&token, &row.sender, &row.corr_id, &row.capability, &row.args_hash).await? {
            return self.finish(&row, "rejected", Some(RefusalReason::Expired), Some("approved"), None).await;
        }
        self.run(&row).await
    }

    /// # Errors
    /// Database failures.
    pub async fn reject(&self, sender: &str, corr_id: &str) -> MeshResult<Outcome> {
        match self.claim(sender, corr_id).await? {
            None => Ok(Outcome::new("not_pending", None)),
            Some(row) => self.finish(&row, "rejected", Some(RefusalReason::OwnerRejected), Some("rejected"), None).await,
        }
    }

    /// Finishes an approved action whose handler returned `pending`: sends `agent.action_result` once.
    ///
    /// # Errors
    /// Database failures.
    pub async fn complete_action(&self, sender: &str, corr_id: &str, capability: &str, result: &AgentResult) -> MeshResult<bool> {
        let claimed = sqlx::query(
            "UPDATE agent_inbound SET state = 'completing', updated_at = ? WHERE sender = ? AND corr_id = ? AND capability = ? AND state = 'running_async'",
        )
        .bind(db_now())
        .bind(sender)
        .bind(corr_id)
        .bind(capability)
        .execute(self.pool.inner())
        .await?;
        if claimed.rows_affected() != 1 {
            return Ok(false);
        }
        let Some(row) = self.inbound_find(sender, corr_id).await? else { return Ok(false) };
        let status = if matches!(result.status.as_str(), "done" | "failed" | "unavailable" | "rejected") { result.status.as_str() } else { "failed" };
        self.finish(&row, status, result.reason, None, result.result.clone()).await?;
        Ok(true)
    }

    /// True while core is still actively running or completing `(sender, corr_id)`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn inbound_is_live(&self, sender: &str, corr_id: &str) -> MeshResult<bool> {
        let live: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM agent_inbound WHERE sender = ? AND corr_id = ? AND state IN ('running', 'running_async', 'completing'))",
        )
        .bind(sender)
        .bind(corr_id)
        .fetch_one(self.pool.inner())
        .await?;
        Ok(live)
    }

    /// Finishes an owner-side call whose handler returned `pending` once, and tells the owner UI (`agent-mesh.result`).
    ///
    /// # Errors
    /// Database failures.
    pub async fn complete_local_call(&self, corr_id: &str, capability: &str, result: &AgentResult) -> MeshResult<bool> {
        if !self.registry.complete_local(&self.pool, corr_id, capability, result).await? {
            return Ok(false);
        }
        let event = json!({ "corr_id": corr_id, "status": result.status, "reason": result.reason.map(RefusalReason::as_str), "source": "local" });
        self.node.broadcast("agent-mesh", "agent-mesh.result", &event).await;
        Ok(true)
    }

    /// Ends asynchronous actions running past their capability's async limit as `failed` / `expired`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn expire_async(&self) -> MeshResult<usize> {
        let minute_ago = db_time(chrono::Utc::now() - chrono::Duration::minutes(1));
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'running_async' AND updated_at < ?")
            .bind(minute_ago)
            .fetch_all(self.pool.inner())
            .await?;
        let mut count = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            let default = self.registry.default_async_minutes();
            let minutes = self.registry.capability(&row.capability).map_or(default, |c| c.async_minutes(default));
            let updated = row.updated_at.as_deref().and_then(parse_db_time).unwrap_or_else(chrono::Utc::now);
            if updated >= chrono::Utc::now() - chrono::Duration::minutes(i64::from(minutes)) && !row.past_deadline() {
                continue;
            }
            let fields = json!({ "summary": "The action expired." }).as_object().cloned();
            let expired = AgentResult::new("failed", &row.corr_id, fields, Some(RefusalReason::Expired));
            if self.complete_action(&row.sender, &row.corr_id, &row.capability, &expired).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Approved actions whose handler had no answerer run again here.
    ///
    /// # Errors
    /// Database failures.
    pub async fn retry_approved(&self, limit: i64) -> MeshResult<usize> {
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'approved_waiting' ORDER BY id LIMIT ?")
            .bind(limit)
            .fetch_all(self.pool.inner())
            .await?;
        let mut done = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            if self.inbound_claim(row.id, "approved_waiting", "deciding").await?
                && let Some(fresh) = self.inbound_by_id(row.id).await?
                && self.run(&fresh).await?.status != "approved_waiting"
            {
                done += 1;
            }
        }
        Ok(done)
    }

    /// Ends approved actions that waited too long for the answerer as `unavailable`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn expire_waiting_actions(&self, limit: i64) -> MeshResult<usize> {
        let since = db_time(chrono::Utc::now() - chrono::Duration::hours(WAIT_HOURS));
        let rows = sqlx::query(
            "SELECT * FROM agent_inbound WHERE state = 'approved_waiting' AND (attempts >= ? OR waiting_since < ? OR deadline_at < ?) ORDER BY id LIMIT ?",
        )
        .bind(WAIT_ATTEMPTS)
        .bind(since)
        .bind(db_now())
        .bind(limit)
        .fetch_all(self.pool.inner())
        .await?;
        let mut done = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            if self.inbound_claim(row.id, "approved_waiting", "deciding").await?
                && let Some(fresh) = self.inbound_by_id(row.id).await?
            {
                self.finish(&fresh, "unavailable", None, Some("approved"), None).await?;
                done += 1;
            }
        }
        Ok(done)
    }

    async fn run(&self, row: &InboundRow) -> MeshResult<Outcome> {
        if row.past_deadline() {
            return self.finish(row, "rejected", Some(RefusalReason::Expired), Some("approved"), None).await;
        }
        if self.registry.capability(&row.capability).is_none() {
            return self.finish(row, "unavailable", None, Some("approved"), None).await;
        }
        self.inbound_set_state(row.id, "running", None).await?;
        let invoked = self
            .registry
            .invoke(&self.pool, &row.capability, self.args_for(row), self.caller_for(row), Some(&row.corr_id), None)
            .await?;
        let Ok(result) = invoked else {
            self.inbound_requeue(row, "approved_waiting").await?;
            return Ok(Outcome::new("approved_waiting", None));
        };
        if result.status == "pending" {
            self.inbound_set_state(row.id, "running_async", None).await?;
            let running = AuditCompletion {
                owner_decision: Some("approved".into()),
                result: Some("running".into()),
                ..AuditCompletion::default()
            };
            self.audit_complete(&row.sender, &row.corr_id, running).await?;
            return Ok(Outcome::new("running", None));
        }
        let status = if matches!(result.status.as_str(), "done" | "failed" | "unavailable" | "rejected") { result.status.as_str() } else { "failed" };
        self.finish(row, status, result.reason, Some("approved"), result.result.clone()).await
    }

    /// Expires queued actions older than 7 days or past their deadline, and those whose sender left the roster.
    ///
    /// # Errors
    /// Database failures.
    pub async fn expire_pending(&self) -> MeshResult<usize> {
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state = 'pending_approval' ORDER BY created_at")
            .fetch_all(self.pool.inner())
            .await?;
        let week_ago = chrono::Utc::now() - chrono::Duration::days(EXPIRY_DAYS);
        let mut count = 0;
        for row in rows.iter().map(InboundRow::from_row) {
            let old = row.created_at.as_deref().and_then(parse_db_time).is_some_and(|c| c < week_ago);
            let reason = if old || row.past_deadline() {
                Some(RefusalReason::Expired)
            } else {
                match row.project() {
                    Some(project) if self.is_member(&row.sender, &project).await? => None,
                    _ => Some(RefusalReason::NotMember),
                }
            };
            if let Some(reason) = reason
                && self.claim(&row.sender, &row.corr_id).await?.is_some()
            {
                self.finish(&row, "rejected", Some(reason), None, None).await?;
                count += 1;
            }
        }
        Ok(count)
    }

    /// After a crash: an undecided row goes back to the owner, a read being answered back to the model queue, and an
    /// action that may have run ends as `failed`, never run twice.
    ///
    /// # Errors
    /// Database failures.
    pub async fn recover_stuck(&self, minutes: i64) -> MeshResult<usize> {
        let before = db_time(chrono::Utc::now() - chrono::Duration::minutes(minutes));
        let mut count = 0;
        for (from, to) in [("deciding", "pending_approval"), ("answering", "queued_model")] {
            count += sqlx::query("UPDATE agent_inbound SET state = ?, updated_at = ? WHERE state = ? AND updated_at < ?")
                .bind(to)
                .bind(db_now())
                .bind(from)
                .bind(&before)
                .execute(self.pool.inner())
                .await?
                .rows_affected() as usize;
        }
        let rows = sqlx::query("SELECT * FROM agent_inbound WHERE state IN ('running', 'completing') AND updated_at < ?")
            .bind(&before)
            .fetch_all(self.pool.inner())
            .await?;
        for row in rows.iter().map(InboundRow::from_row) {
            let fields = json!({ "summary": "The action was interrupted." }).as_object().cloned();
            self.finish(&row, "failed", None, Some("approved"), fields).await?;
            count += 1;
        }
        Ok(count)
    }

    /// Moves the row out of `pending_approval` atomically, so a double click runs the action once.
    async fn claim(&self, sender: &str, corr_id: &str) -> MeshResult<Option<InboundRow>> {
        let claimed = sqlx::query("UPDATE agent_inbound SET state = 'deciding', updated_at = ? WHERE sender = ? AND corr_id = ? AND state = 'pending_approval'")
            .bind(db_now())
            .bind(sender)
            .bind(corr_id)
            .execute(self.pool.inner())
            .await?;
        if claimed.rows_affected() != 1 {
            return Ok(None);
        }
        self.inbound_find(sender, corr_id).await
    }

    async fn finish(
        &self,
        row: &InboundRow,
        status: &str,
        reason: Option<RefusalReason>,
        owner_decision: Option<&str>,
        result: Option<Map<String, Value>>,
    ) -> MeshResult<Outcome> {
        let fields = result.as_ref().filter(|r| !r.is_empty());
        let summary = match fields {
            None => String::new(),
            Some(r) => result_text(Some(r), if r.get("summary").is_some_and(Value::is_string) { "summary" } else { "text" }),
        };
        let artifacts = result_artifacts(fields);

        self.inbound_set_state(row.id, status, reason.map(RefusalReason::as_str)).await?;
        if let Some(thread_id) = &row.thread_id
            && let Some(thread) = self.thread_for_sender(thread_id, &row.sender).await?
        {
            self.thread_set_waiting(&thread, false).await?;
            self.release_held(thread.id).await?;
        }
        let tools = result_strings(fields, "tools");
        self.audit_complete(
            &row.sender,
            &row.corr_id,
            AuditCompletion {
                owner_decision: owner_decision.map(str::to_string),
                result: Some(reason.map_or_else(|| status.to_string(), |r| format!("{status}:{}", r.as_str()))),
                summary: Some(truncate(&summary, 500)),
                tools: Some(tools),
                cost: Some(result_cost(fields)),
            },
        )
        .await?;
        let mut reply = json!({ "status": status, "summary": truncate(&summary, TEXT_MAX), "artifacts": artifacts });
        if let Some(reason) = reason {
            reply["reason"] = json!(reason.as_str());
        }
        self.reply_send(row, ACTION_RESULT, reply).await?;
        self.node.broadcast("agent-mesh", "agent-mesh.inbox-changed", &json!({ "what": "approval" })).await;
        Ok(Outcome::new(status, reason))
    }
}
