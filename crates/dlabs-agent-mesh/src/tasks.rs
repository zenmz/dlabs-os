//! Tasks between peers (`dtask`): the assignee's review inbox, the assigner's outbox, handovers, and the core todo handler.

use crate::AgentMesh;
use crate::audit::AuditEntry;
use crate::error::{AgentMeshError, MeshResult};
use crate::policy::PolicyRequest;
use crate::project_ref::ProjectRef;
use crate::refusal_reason::RefusalReason;
use crate::support::{db_now, row_json, truncate, uuid};
use serde_json::{Map, Value, json};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use std::sync::Arc;

pub const APP: &str = "dtask";
pub const KINDS: [&str; 3] = ["code", "spec", "general"];
pub const STATUSES: [&str; 6] = ["todo", "in_progress", "review", "blocked", "done", "cancelled"];
pub const HANDOVER_DAYS: i64 = 7;
/// Workspace card status => `task.status` reported to the assigner.
pub const CORE_STATUS_MAP: [(&str, &str); 4] = [("todo", "todo"), ("in_progress", "in_progress"), ("done", "done"), ("archived", "cancelled")];

/// A package that takes peer tasks of one kind (`TaskKindHandler`); kinds without one land as a core todo card.
/// The task waits for the owner's review; the package reports back through `task_package_report`.
#[async_trait::async_trait]
pub trait TaskKindHandler: Send + Sync {
    /// Sent back as `task.ack.accepted_by_app` and stored as the task's `handler`.
    fn slug(&self) -> String;
    /// A task landed or was reopened, with the owner-confirmed repo of its project: the local id of the handler's
    /// own record, empty while it waits unlinked.
    async fn receive(&self, task: &InboxTask, repo_path: Option<String>) -> Result<String, String>;
    /// `changes` holds `title`, `description` and/or `due` as sent by the assigner.
    async fn update(&self, task: &InboxTask, changes: &Map<String, Value>) -> Result<(), String>;
    async fn unassign(&self, task: &InboxTask, reason: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct InboxTask {
    pub id: i64,
    pub task_ref: String,
    pub project_ref: Value,
    pub assigner: String,
    pub kind: String,
    pub title: String,
    pub description: Option<String>,
    pub due: Option<String>,
    pub handler: String,
    pub local_ref: Option<String>,
    pub state: String,
    pub reject_reason: Option<String>,
    pub seq_in: Map<String, Value>,
    pub seq_out: i64,
    pub pending_handover: Option<Value>,
}

impl InboxTask {
    fn from_row(row: &SqliteRow) -> Self {
        let json = |name: &str| row.try_get::<String, _>(name).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        Self {
            id: row.try_get("id").unwrap_or(0),
            task_ref: row.try_get("task_ref").unwrap_or_default(),
            project_ref: json("project_ref").unwrap_or(Value::Null),
            assigner: row.try_get("assigner").unwrap_or_default(),
            kind: row.try_get("kind").unwrap_or_default(),
            title: row.try_get("title").unwrap_or_default(),
            description: row.try_get("description").unwrap_or(None),
            due: row.try_get("due").unwrap_or(None),
            handler: row.try_get("handler").unwrap_or_default(),
            local_ref: row.try_get("local_ref").unwrap_or(None),
            state: row.try_get("state").unwrap_or_default(),
            reject_reason: row.try_get("reject_reason").unwrap_or(None),
            seq_in: json("seq_in").and_then(|v| v.as_object().cloned()).unwrap_or_default(),
            seq_out: row.try_get("seq_out").unwrap_or(0),
            pending_handover: json("pending_handover").filter(Value::is_object),
        }
    }

    #[must_use]
    pub fn project(&self) -> Option<ProjectRef> {
        ProjectRef::try_from_value(&self.project_ref)
    }

    /// What a package handler sees of the task.
    #[must_use]
    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id, "task_ref": self.task_ref, "project_ref": self.project_ref, "assigner": self.assigner, "kind": self.kind,
            "title": self.title, "description": self.description, "due": self.due, "handler": self.handler,
            "local_ref": self.local_ref, "state": self.state,
        })
    }
}

fn valid_ref(value: Option<&Value>) -> bool {
    value.and_then(Value::as_str).is_some_and(|r| {
        (1..=128).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'-'))
    })
}

fn opt_string(value: Option<&Value>) -> Option<Option<String>> {
    match value {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(s)) => Some(Some(s.clone())),
        Some(_) => None,
    }
}

impl AgentMesh {
    async fn task_find(&self, id: i64) -> MeshResult<Option<InboxTask>> {
        let row = sqlx::query("SELECT * FROM agent_task_inbox WHERE id = ?").bind(id).fetch_optional(self.pool.inner()).await?;
        Ok(row.as_ref().map(InboxTask::from_row))
    }

    async fn task_update(&self, id: i64, sets: &str, binds: Vec<Value>) -> MeshResult<()> {
        let sql = format!("UPDATE agent_task_inbox SET {sets}, updated_at = ? WHERE id = ?");
        let mut query = sqlx::query(&sql);
        for value in binds {
            query = match value {
                Value::Null => query.bind(None::<String>),
                Value::String(s) => query.bind(s),
                Value::Number(n) => query.bind(n.as_i64()),
                other => query.bind(other.to_string()),
            };
        }
        query.bind(db_now()).bind(id).execute(self.pool.inner()).await?;
        Ok(())
    }

    async fn task_send(&self, recipient: &str, msg_type: &str, task_ref: &str, payload: Value) {
        let id = format!("{msg_type}:{task_ref}:{}", uuid());
        if let Err(error) = self.node.send(recipient, APP, msg_type, &id, &without_nulls(payload)).await {
            tracing::debug!(%error, "agent mesh: task message not sent");
        }
    }

    async fn inbox_changed(&self, what: &str) {
        self.node.broadcast("agent-mesh", "agent-mesh.inbox-changed", &json!({ "what": what })).await;
    }

    /// Hands peer tasks of `kind` to a package from now on.
    ///
    /// # Errors
    /// `Invalid` for a kind outside `KINDS`.
    pub fn register_task_handler(&self, kind: &str, handler: Arc<dyn TaskKindHandler>) -> MeshResult<()> {
        if !KINDS.contains(&kind) {
            return Err(AgentMeshError::Invalid(format!("Unknown task kind {kind}.")));
        }
        let mut handlers = self.task_handlers.write().map_err(|_| AgentMeshError::Invalid("task handlers lock poisoned".into()))?;
        handlers.insert(kind.to_string(), handler);
        Ok(())
    }

    fn package_handler(&self, kind: &str) -> Option<Arc<dyn TaskKindHandler>> {
        self.task_handlers.read().ok()?.get(kind).cloned()
    }

    /// The package that took `task`, when it is still registered for the task's kind; `None` means the core card.
    fn handler_of(&self, task: &InboxTask) -> Option<Arc<dyn TaskKindHandler>> {
        self.package_handler(&task.kind).filter(|h| h.slug() == task.handler)
    }

    /// A package handler reports on the task it holds as `local_ref`: `accept` takes it out of review (as the owner
    /// accepting it), `status` goes to the assigner once accepted. The task's state afterwards, `None` when no task matches.
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_package_report(
        &self,
        handler: &str,
        local_ref: &str,
        accept: bool,
        status: Option<&str>,
        progress: Option<i64>,
        note: Option<&str>,
    ) -> MeshResult<Option<String>> {
        if handler == "core" || local_ref.is_empty() {
            return Ok(None);
        }
        let row = sqlx::query("SELECT * FROM agent_task_inbox WHERE handler = ? AND local_ref = ? LIMIT 1")
            .bind(handler)
            .bind(local_ref)
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(task) = row.as_ref().map(InboxTask::from_row) else { return Ok(None) };
        if accept && task.state == "review" {
            self.task_accept(task.id).await?;
        }
        if let Some(status) = status
            && self.task_find(task.id).await?.is_some_and(|t| t.state == "accepted")
        {
            self.task_report_status(task.id, status, progress, note).await?;
        }
        Ok(self.task_find(task.id).await?.map(|t| t.state))
    }

    /// Sets `local_ref` on an unlinked inbox task handled by `handler` once the package maps it locally.
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_package_link(&self, handler: &str, id: i64, local_ref: &str) -> MeshResult<Option<String>> {
        if handler == "core" || local_ref.is_empty() {
            return Ok(None);
        }
        let Some(task) = self.task_find(id).await? else { return Ok(None) };
        if task.handler != handler
            || !matches!(task.state.as_str(), "review" | "accepted")
            || task.local_ref.as_deref().is_some_and(|r| !r.is_empty())
        {
            return Ok(None);
        }
        self.task_update(task.id, "local_ref = ?", vec![json!(local_ref)]).await?;
        Ok(self.task_find(id).await?.map(|t| t.state))
    }

    // ---- assignee side: owner calls ----

    /// Inbox rows newest first, as the owner UI lists them.
    ///
    /// # Errors
    /// Database failures.
    pub async fn tasks_inbox(&self) -> MeshResult<Vec<Value>> {
        let rows = sqlx::query("SELECT * FROM agent_task_inbox ORDER BY updated_at DESC LIMIT 200").fetch_all(self.pool.inner()).await?;
        Ok(rows.iter().map(|r| Value::Object(row_json(r, &["project_ref", "seq_in", "pending_handover"], &[], &[]))).collect())
    }

    /// The assigner side: each assigned task with its last status, rejection, or release.
    ///
    /// # Errors
    /// Database failures.
    pub async fn tasks_outbox(&self) -> MeshResult<Vec<Value>> {
        let rows = sqlx::query(
            "SELECT * FROM agent_task_outbox ORDER BY updated_at DESC LIMIT 200",
        )
        .fetch_all(self.pool.inner())
        .await?;
        Ok(rows.iter().map(|r| Value::Object(row_json(r, &[], &[], &[]))).collect())
    }

    /// The owner accepts a task in review; `None` when it is not in review.
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_accept(&self, id: i64) -> MeshResult<Option<String>> {
        let Some(task) = self.task_find(id).await?.filter(|t| t.state == "review") else { return Ok(None) };
        self.task_update(task.id, "state = ?", vec![json!("accepted")]).await?;
        self.task_report_status(task.id, "todo", None, None).await?;
        Ok(self.task_find(id).await?.map(|t| t.state))
    }

    /// The owner rejects a task in review or accepted; `None` otherwise.
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_reject(&self, id: i64, reason: RefusalReason) -> MeshResult<Option<String>> {
        let Some(task) = self.task_find(id).await?.filter(|t| matches!(t.state.as_str(), "review" | "accepted")) else { return Ok(None) };
        self.task_update(task.id, "state = ?, reject_reason = ?", vec![json!("rejected"), json!(reason.as_str())]).await?;
        self.task_send(&task.assigner, "task.reject", &task.task_ref, json!({ "task_ref": task.task_ref, "reason": reason.as_str() })).await;
        Ok(self.task_find(id).await?.map(|t| t.state))
    }

    /// Sends `task.status` to the assigner of record; never after `task.unassign`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_report_status(&self, id: i64, status: &str, progress: Option<i64>, note: Option<&str>) -> MeshResult<()> {
        let Some(task) = self.task_find(id).await? else { return Ok(()) };
        if !STATUSES.contains(&status) || matches!(task.state.as_str(), "unassigned" | "rejected") {
            return Ok(());
        }
        let seq = task.seq_out + 1;
        self.task_update(task.id, "seq_out = ?", vec![json!(seq)]).await?;
        let payload = json!({
            "task_ref": task.task_ref, "seq": seq, "status": status,
            "progress": progress.map(|p| p.clamp(0, 100)), "note": note.map(|n| truncate(n, 2000)),
        });
        self.task_send(&task.assigner, "task.status", &task.task_ref, payload).await;
        Ok(())
    }

    /// The owner confirms (or declines) a handover from a sender that is not the project creator; the new assigner
    /// or `None` when no handover is pending.
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_decide_handover(&self, id: i64, confirm: bool) -> MeshResult<Option<String>> {
        let Some(task) = self.task_find(id).await? else { return Ok(None) };
        let Some(pending) = task.pending_handover.clone() else { return Ok(None) };
        self.task_update(task.id, "pending_handover = ?", vec![Value::Null]).await?;
        let sender = pending["sender"].as_str().unwrap_or_default().to_string();
        let received = pending["received_at"].as_i64().unwrap_or(0);
        let reason = if !confirm {
            Some(RefusalReason::HandoverRefused)
        } else if received < (chrono::Utc::now() - chrono::Duration::days(HANDOVER_DAYS)).timestamp() {
            Some(RefusalReason::Expired)
        } else if let Some(early) = self.preflight(&sender) {
            Some(early)
        } else {
            match task.project() {
                Some(project) => self.decide_member(&PolicyRequest::new(&sender, "assign", project, "")).await?,
                None => Some(RefusalReason::NotMember),
            }
        };
        if let Some(reason) = reason {
            self.task_send(&sender, "task.reject", &task.task_ref, json!({ "task_ref": task.task_ref, "reason": reason.as_str() })).await;
        } else {
            let fresh = self.task_find(id).await?.unwrap_or(task);
            self.task_handover(&fresh, &sender, &pending["payload"]).await?;
        }
        Ok(self.task_find(id).await?.map(|t| t.assigner))
    }

    /// Expires handovers the owner did not confirm within 7 days.
    ///
    /// # Errors
    /// Database failures.
    pub async fn tasks_expire_handovers(&self) -> MeshResult<usize> {
        let rows = sqlx::query("SELECT * FROM agent_task_inbox WHERE pending_handover IS NOT NULL").fetch_all(self.pool.inner()).await?;
        let cutoff = (chrono::Utc::now() - chrono::Duration::days(HANDOVER_DAYS)).timestamp();
        let mut count = 0;
        for task in rows.iter().map(InboxTask::from_row) {
            let Some(pending) = &task.pending_handover else { continue };
            let at = pending["received_at"].as_i64().unwrap_or(0);
            if at > 0 && at < cutoff {
                let sender = pending["sender"].as_str().unwrap_or_default().to_string();
                self.task_update(task.id, "pending_handover = ?", vec![Value::Null]).await?;
                self.task_send(&sender, "task.reject", &task.task_ref, json!({ "task_ref": task.task_ref, "reason": "expired" })).await;
                count += 1;
            }
        }
        Ok(count)
    }

    /// A workspace card created by the core handler changed status: report it to the assigner (accepting a task in review).
    ///
    /// # Errors
    /// Database failures.
    pub async fn task_card_status_changed(&self, inbox_id: i64, card_status: &str) -> MeshResult<()> {
        let Some(status) = CORE_STATUS_MAP.iter().find(|(card, _)| *card == card_status).map(|(_, s)| *s) else { return Ok(()) };
        let Some(task) = self.task_find(inbox_id).await?.filter(|t| t.handler == "core") else { return Ok(()) };
        if task.state == "review" {
            self.task_update(task.id, "state = ?", vec![json!("accepted")]).await?;
            self.task_report_status(task.id, "todo", None, None).await?;
        }
        self.task_report_status(task.id, status, None, None).await
    }

    // ---- assigner side ----

    /// Assigns a task to a peer and records it in the outbox.
    ///
    /// # Errors
    /// `Invalid` for an unknown kind or a malformed task_ref.
    #[allow(clippy::too_many_arguments)]
    pub async fn task_assign(
        &self,
        assignee: &str,
        project: &ProjectRef,
        task_ref: &str,
        kind: &str,
        title: &str,
        description: Option<&str>,
        due: Option<&str>,
        repo_hint: Option<&str>,
        assigned_by_name: &str,
    ) -> MeshResult<()> {
        if !KINDS.contains(&kind) || !valid_ref(Some(&json!(task_ref))) {
            return Err(AgentMeshError::Invalid("The task needs a kind and a task_ref.".into()));
        }
        sqlx::query(
            "INSERT INTO agent_task_outbox (task_ref, assignee, project_key, project_ref, state, created_at, updated_at) VALUES (?, ?, ?, ?, 'sent', ?, ?)
             ON CONFLICT(task_ref, assignee) DO UPDATE SET project_ref = excluded.project_ref, state = 'sent', reason = NULL, status = NULL,
             accepted_by_app = NULL, updated_at = excluded.updated_at",
        )
        .bind(task_ref)
        .bind(assignee)
        .bind(project.key())
        .bind(project.to_value().to_string())
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        let payload = json!({
            "task_ref": task_ref, "kind": kind, "title": truncate(title, 255),
            "description": description.map(|d| truncate(d, 20000)), "due": due, "project_ref": project.to_value(),
            "repo_hint": repo_hint, "assigned_by": self.self_id(), "assigned_by_name": truncate(assigned_by_name, 120),
        });
        self.task_send(assignee, "task.assign", task_ref, payload).await;
        Ok(())
    }

    // ---- inbound messages ----

    /// Handles one `dtask` frame with a verified `sender`.
    ///
    /// # Errors
    /// Database failures and an unreadable contact directory (the frame is replayed).
    pub async fn handle_task_frame(&self, frame: &Value) -> MeshResult<()> {
        let (Some(msg_type), Some(sender)) = (frame["msg_type"].as_str(), frame["sender"].as_str().filter(|s| ProjectRef::is_endpoint_id(s))) else {
            return Ok(());
        };
        let data = frame["payload"].as_str().and_then(|p| serde_json::from_str::<Value>(p).ok()).unwrap_or(Value::Null);
        let message_id = frame["id"].as_str().filter(|id| !id.is_empty()).map(|id| format!("{APP}:{id}"));
        if !data.is_object() || !valid_ref(data.get("task_ref")) {
            return self.task_drop(sender, msg_type, "malformed", message_id, "dropped").await;
        }
        if msg_type != "task.assign"
            && let Some(early) = self.preflight(sender)
        {
            return self.task_drop(sender, msg_type, early.as_str(), message_id, "denied").await;
        }
        match msg_type {
            "task.assign" => self.receive_assign(sender, &data, message_id).await,
            "task.update" | "task.unassign" => self.receive_change(sender, msg_type, &data, message_id).await,
            "task.ack" | "task.reject" | "task.status" | "task.released" => self.receive_from_assignee(sender, msg_type, &data, message_id).await,
            _ => Ok(()),
        }
    }

    async fn receive_assign(&self, sender: &str, data: &Value, message_id: Option<String>) -> MeshResult<()> {
        let project = data.get("project_ref").and_then(ProjectRef::try_from_value);
        let kind = data.get("kind").and_then(Value::as_str).filter(|k| KINDS.contains(k));
        let title = data.get("title").and_then(Value::as_str).filter(|t| !t.is_empty());
        let description = opt_string(data.get("description"));
        let due = opt_string(data.get("due"));
        let repo_hint = opt_string(data.get("repo_hint"));
        let name = match data.get("assigned_by_name") {
            None => Some(String::new()),
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => None,
        };
        let (Some(project), Some(kind), Some(title), Some(description), Some(due), Some(repo_hint), Some(name)) =
            (project, kind, title, description, due, repo_hint, name)
        else {
            return self.task_drop(sender, "task.assign", "malformed", message_id, "dropped").await;
        };
        if data.get("assigned_by").and_then(Value::as_str) != Some(sender) {
            return self.task_drop(sender, "task.assign", "malformed", message_id, "dropped").await;
        }
        let task_ref = data["task_ref"].as_str().unwrap_or_default().to_string();
        if let Some(early) = self.preflight(sender) {
            return self.task_refuse(sender, &task_ref, &project, early, message_id).await;
        }
        if !self.is_known(sender).await? {
            return self.task_drop(sender, "task.assign", "unknown_sender", message_id, "denied").await;
        }

        let existing = sqlx::query("SELECT * FROM agent_task_inbox WHERE project_key = ? AND task_ref = ?")
            .bind(project.key())
            .bind(&task_ref)
            .fetch_optional(self.pool.inner())
            .await?
            .as_ref()
            .map(InboxTask::from_row);
        if let Some(existing) = &existing
            && existing.assigner == sender
        {
            if existing.state == "rejected" {
                let reason = existing.reject_reason.clone().unwrap_or_else(|| RefusalReason::OwnerRejected.as_str().to_string());
                self.task_send(sender, "task.reject", &task_ref, json!({ "task_ref": task_ref, "reason": reason })).await;
                return Ok(());
            }
            if existing.state != "unassigned" {
                self.task_ack(existing).await;
                return Ok(());
            }
        }

        if let Some(reason) = self.decide_member(&PolicyRequest::new(sender, "assign", project.clone(), "")).await? {
            return self.task_refuse(sender, &task_ref, &project, reason, message_id).await;
        }
        let title = truncate(title, 255);
        let description = description.map(|d| truncate(&d, 20000));
        let due = due.map(|d| truncate(&d, 32));
        let repo_hint = repo_hint.map(|h| truncate(&h, 512));

        let Some(existing) = existing else {
            let handler = self.package_handler(kind).map_or_else(|| "core".to_string(), |h| h.slug());
            let inserted = sqlx::query(
                "INSERT INTO agent_task_inbox (task_ref, project_key, project_ref, assigner, assigner_name, kind, title, description, due,
                 repo_hint, handler, state, seq_in, seq_out, created_at, updated_at)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'review', '[]', 0, ?, ?)",
            )
            .bind(&task_ref)
            .bind(project.key())
            .bind(project.to_value().to_string())
            .bind(sender)
            .bind(truncate(&name, 120))
            .bind(kind)
            .bind(&title)
            .bind(&description)
            .bind(&due)
            .bind(&repo_hint)
            .bind(handler)
            .bind(db_now())
            .bind(db_now())
            .execute(self.pool.inner())
            .await?;
            if let Some(task) = self.task_find(inserted.last_insert_rowid()).await? {
                self.task_land(&task, message_id, "assigned").await?;
            }
            return Ok(());
        };

        if existing.assigner == sender {
            self.task_update(
                existing.id,
                "title = ?, description = ?, due = ?, repo_hint = ?, state = 'review'",
                vec![json!(title), json!(description), json!(due), json!(repo_hint)],
            )
            .await?;
            if let Some(task) = self.task_find(existing.id).await? {
                self.task_land(&task, message_id, "reopened").await?;
            }
            return Ok(());
        }

        let previous = existing.pending_handover.as_ref().and_then(|p| p["sender"].as_str()).map(str::to_string);
        if let Some(previous) = previous.filter(|p| p != sender) {
            self.task_send(&previous, "task.reject", &task_ref, json!({ "task_ref": task_ref, "reason": "handover_refused" })).await;
        }
        if sender == project.creator {
            self.task_update(existing.id, "pending_handover = ?", vec![Value::Null]).await?;
            let fresh = self.task_find(existing.id).await?.unwrap_or(existing);
            return self.task_handover(&fresh, sender, data).await;
        }
        let pending = json!({ "sender": sender, "payload": data, "received_at": chrono::Utc::now().timestamp() });
        self.task_update(existing.id, "pending_handover = ?", vec![json!(pending.to_string())]).await?;
        self.audit_record(AuditEntry {
            project: Some(project),
            summary: Some("handover awaits owner".into()),
            message_id,
            ..AuditEntry::new(sender, "assign", "queued")
        })
        .await?;
        self.inbox_changed("handover").await;
        Ok(())
    }

    async fn task_handover(&self, task: &InboxTask, new_assigner: &str, data: &Value) -> MeshResult<()> {
        let previous = task.assigner.clone();
        let reopen = task.state == "unassigned";
        let mut seq = task.seq_in.clone();
        seq.remove(new_assigner);
        let name = data.get("assigned_by_name").and_then(Value::as_str).map(|n| truncate(n, 120)).unwrap_or_default();
        let state = if reopen { "review".to_string() } else { task.state.clone() };
        self.task_update(
            task.id,
            "assigner = ?, assigner_name = ?, seq_in = ?, seq_out = 0, state = ?",
            vec![json!(new_assigner), json!(name), json!(seq_json(&seq)), json!(state)],
        )
        .await?;
        self.task_send(&previous, "task.released", &task.task_ref, json!({ "task_ref": task.task_ref, "new_assigner": new_assigner })).await;
        let Some(fresh) = self.task_find(task.id).await? else { return Ok(()) };
        if reopen {
            return self.task_land(&fresh, None, "reopened").await;
        }
        self.task_ack(&fresh).await;
        Ok(())
    }

    /// Lands the task with its kind's package handler, or the core todo handler (a workspace card) when there is none
    /// or it fails; audits and acks it with the handler's slug.
    async fn task_land(&self, task: &InboxTask, message_id: Option<String>, what: &str) -> MeshResult<()> {
        let mut landed = None;
        if let Some(handler) = self.package_handler(&task.kind) {
            let repo = match task.project() {
                Some(project) => self.repo_bound(&project).await?,
                None => None,
            };
            match handler.receive(task, repo).await {
                Ok(local_ref) => landed = Some((local_ref, handler.slug())),
                Err(error) => tracing::warn!(%error, kind = %task.kind, "agent mesh: task handler failed; the task lands as a core card"),
            }
        }
        let (local_ref, handler) = match landed {
            Some(landed) => landed,
            None => {
                let card = self.core_todo_receive(task).await.map_err(|e| AgentMeshError::Retry(format!("No handler could take the task: {e}")))?;
                (card, "core".to_string())
            }
        };
        self.task_update(task.id, "local_ref = ?, handler = ?", vec![json!(local_ref), json!(handler)]).await?;
        self.audit_record(AuditEntry {
            project: task.project(),
            summary: Some(what.to_string()),
            message_id,
            ..AuditEntry::new(&task.assigner, "assign", "queued")
        })
        .await?;
        let mut fresh = task.clone();
        fresh.handler = handler;
        self.task_ack(&fresh).await;
        self.inbox_changed("task").await;
        Ok(())
    }

    async fn receive_change(&self, sender: &str, msg_type: &str, data: &Value, message_id: Option<String>) -> MeshResult<()> {
        let project = match data.get("project_ref") {
            None => None,
            Some(v) => match ProjectRef::try_from_value(v) {
                Some(p) => Some(p),
                None => return self.task_drop(sender, msg_type, "malformed", message_id, "dropped").await,
            },
        };
        let task_ref = data["task_ref"].as_str().unwrap_or_default();
        let row = match &project {
            Some(p) => sqlx::query("SELECT * FROM agent_task_inbox WHERE task_ref = ? AND assigner = ? AND project_key = ? LIMIT 1")
                .bind(task_ref)
                .bind(sender)
                .bind(p.key())
                .fetch_optional(self.pool.inner())
                .await?,
            None => sqlx::query("SELECT * FROM agent_task_inbox WHERE task_ref = ? AND assigner = ? LIMIT 1")
                .bind(task_ref)
                .bind(sender)
                .fetch_optional(self.pool.inner())
                .await?,
        };
        let task = row.as_ref().map(InboxTask::from_row);
        let seq = data.get("seq").and_then(Value::as_i64).filter(|s| *s >= 1);
        let (Some(task), Some(seq)) = (task.clone(), seq) else {
            let cause = if task.is_none() { "not_assigner" } else { "malformed" };
            return self.task_drop(sender, msg_type, cause, message_id, "dropped").await;
        };
        let member = match task.project() {
            Some(p) => self.is_member(sender, &p).await?,
            None => false,
        };
        if !member {
            return self.task_drop(sender, msg_type, RefusalReason::NotMember.as_str(), message_id, "denied").await;
        }

        let guard = self.task_lock.lock().await;
        let Some(current) = self.task_find(task.id).await? else { return Ok(()) };
        if seq <= current.seq_in.get(sender).and_then(Value::as_i64).unwrap_or(0) {
            return Ok(());
        }
        let mut seq_in = current.seq_in.clone();
        seq_in.insert(sender.to_string(), json!(seq));
        self.task_update(task.id, "seq_in = ?", vec![json!(seq_json(&seq_in))]).await?;
        drop(guard);

        if msg_type == "task.update" {
            let mut changes = Map::new();
            for (field, max) in [("title", 255), ("description", 20000), ("due", 32)] {
                match data.get(field) {
                    Some(Value::String(s)) => {
                        changes.insert(field.into(), json!(truncate(s, max)));
                    }
                    Some(Value::Null) if field != "title" => {
                        changes.insert(field.into(), Value::Null);
                    }
                    _ => {}
                }
            }
            if !changes.is_empty() {
                let sets: Vec<String> = changes.keys().map(|k| format!("{k} = ?")).collect();
                self.task_update(task.id, &sets.join(", "), changes.values().cloned().collect()).await?;
                let fresh = self.task_find(task.id).await?.unwrap_or(task.clone());
                match self.handler_of(&task) {
                    Some(handler) => {
                        if let Err(error) = handler.update(&fresh, &changes).await {
                            tracing::warn!(%error, "agent mesh: task update not applied by its package");
                        }
                    }
                    None if task.handler == "core" => self.core_todo_update(&task, &changes).await?,
                    None => {}
                }
            }
        } else {
            self.task_update(task.id, "state = ?", vec![json!("unassigned")]).await?;
            let reason = data.get("reason").and_then(Value::as_str).map(|r| truncate(r, 500)).unwrap_or_default();
            let fresh = self.task_find(task.id).await?.unwrap_or(task.clone());
            match self.handler_of(&task) {
                Some(handler) => {
                    if let Err(error) = handler.unassign(&fresh, &reason).await {
                        tracing::warn!(%error, "agent mesh: task unassign not applied by its package");
                    }
                }
                None if task.handler == "core" => self.core_todo_unassign(&task).await?,
                None => {}
            }
        }
        self.inbox_changed("task").await;
        Ok(())
    }

    async fn receive_from_assignee(&self, sender: &str, msg_type: &str, data: &Value, message_id: Option<String>) -> MeshResult<()> {
        let task_ref = data["task_ref"].as_str().unwrap_or_default();
        let row = sqlx::query("SELECT id, state, seq_in, note FROM agent_task_outbox WHERE task_ref = ? AND assignee = ?")
            .bind(task_ref)
            .bind(sender)
            .fetch_optional(self.pool.inner())
            .await?;
        let Some(row) = row else {
            return self.task_drop(sender, msg_type, "unmatched", message_id, "dropped").await;
        };
        let id: i64 = row.try_get("id").unwrap_or(0);
        let state: String = row.try_get("state").unwrap_or_default();
        let seq_in: i64 = row.try_get("seq_in").unwrap_or(0);
        if matches!(state.as_str(), "unassigned" | "released") && msg_type != "task.released" {
            return Ok(());
        }
        let update = |sets: &'static str| format!("UPDATE agent_task_outbox SET {sets}, updated_at = ? WHERE id = ?");
        match msg_type {
            "task.status" => {
                let seq = data.get("seq").and_then(Value::as_i64);
                let status = data.get("status").and_then(Value::as_str).filter(|s| STATUSES.contains(s));
                let progress = match data.get("progress") {
                    None | Some(Value::Null) => Some(None),
                    Some(v) => v.as_i64().filter(|p| (0..=100).contains(p)).map(Some),
                };
                let note = opt_string(data.get("note"));
                let (Some(seq), Some(status), Some(progress), Some(note)) = (seq, status, progress, note) else { return Ok(()) };
                if seq <= seq_in {
                    return Ok(());
                }
                sqlx::query(&update("seq_in = ?, status = ?, progress = ?, note = ?"))
                    .bind(seq)
                    .bind(status)
                    .bind(progress)
                    .bind(note.map(|n| truncate(&n, 2000)))
                    .bind(db_now())
                    .bind(id)
                    .execute(self.pool.inner())
                    .await?;
            }
            "task.ack" => {
                let Some(app) = data.get("accepted_by_app").and_then(Value::as_str).filter(|a| {
                    let mut b = a.bytes();
                    a.len() <= 64
                        && matches!(b.next(), Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit())
                        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
                }) else {
                    return Ok(());
                };
                sqlx::query(&update("state = 'acked', accepted_by_app = ?")).bind(app).bind(db_now()).bind(id).execute(self.pool.inner()).await?;
            }
            "task.reject" => {
                let Some(reason) = data.get("reason").and_then(Value::as_str).and_then(RefusalReason::from_str_lossy) else { return Ok(()) };
                sqlx::query(&update("state = 'rejected', reason = ?")).bind(reason.as_str()).bind(db_now()).bind(id).execute(self.pool.inner()).await?;
            }
            _ => {
                if !data.get("new_assigner").and_then(Value::as_str).is_some_and(ProjectRef::is_endpoint_id) {
                    return Ok(());
                }
                sqlx::query(&update("state = 'released'")).bind(db_now()).bind(id).execute(self.pool.inner()).await?;
            }
        }
        Ok(())
    }

    async fn task_refuse(&self, sender: &str, task_ref: &str, project: &ProjectRef, reason: RefusalReason, message_id: Option<String>) -> MeshResult<()> {
        self.audit_refusal(AuditEntry {
            project: Some(project.clone()),
            reason: Some(reason.as_str().into()),
            message_id,
            ..AuditEntry::new(sender, "assign", "rejected")
        })
        .await?;
        self.task_send(sender, "task.reject", task_ref, json!({ "task_ref": task_ref, "reason": reason.as_str() })).await;
        Ok(())
    }

    async fn task_ack(&self, task: &InboxTask) {
        self.task_send(&task.assigner, "task.ack", &task.task_ref, json!({ "task_ref": task.task_ref, "accepted_by_app": task.handler })).await;
    }

    async fn task_drop(&self, sender: &str, msg_type: &str, cause: &str, message_id: Option<String>, decision: &str) -> MeshResult<()> {
        self.audit_refusal(AuditEntry {
            summary: Some(cause.to_string()),
            message_id,
            ..AuditEntry::new(&truncate(sender, 64), &truncate(msg_type, 32), decision)
        })
        .await
    }

    // ---- core todo handler: the task lands as a workspace card ----

    async fn core_todo_receive(&self, task: &InboxTask) -> MeshResult<String> {
        let by_ref = match task.local_ref.as_deref().and_then(|r| r.parse::<i64>().ok()) {
            Some(id) => sqlx::query_scalar::<_, i64>("SELECT id FROM workspace_tasks WHERE id = ?").bind(id).fetch_optional(self.pool.inner()).await?,
            None => None,
        };
        let card = match by_ref {
            Some(id) => Some(id),
            None => sqlx::query_scalar::<_, i64>(
                "SELECT id FROM workspace_tasks WHERE json_extract(metadata, '$.p2p_task_ref') = ? AND json_extract(metadata, '$.p2p_task_inbox_id') = ? LIMIT 1",
            )
            .bind(&task.task_ref)
            .bind(task.id)
            .fetch_optional(self.pool.inner())
            .await?,
        };
        let metadata = json!({ "p2p_task_ref": task.task_ref, "p2p_task_inbox_id": task.id, "p2p_assigner": task.assigner }).to_string();
        let tags = json!(["p2p", "assigned"]).to_string();
        let id = match card {
            Some(id) => {
                sqlx::query(
                    "UPDATE workspace_tasks SET title = ?, description = ?, status = 'todo', priority = 'medium', tags = ?, metadata = ?, updated_at = ? WHERE id = ?",
                )
                .bind(&task.title)
                .bind(&task.description)
                .bind(&tags)
                .bind(&metadata)
                .bind(db_now())
                .bind(id)
                .execute(self.pool.inner())
                .await?;
                id
            }
            None => sqlx::query(
                "INSERT INTO workspace_tasks (uuid, title, description, status, priority, tags, metadata, created_at, updated_at)
                 VALUES (?, ?, ?, 'todo', 'medium', ?, ?, ?, ?)",
            )
            .bind(uuid())
            .bind(&task.title)
            .bind(&task.description)
            .bind(&tags)
            .bind(&metadata)
            .bind(db_now())
            .bind(db_now())
            .execute(self.pool.inner())
            .await?
            .last_insert_rowid(),
        };
        Ok(id.to_string())
    }

    async fn core_todo_update(&self, task: &InboxTask, changes: &Map<String, Value>) -> MeshResult<()> {
        let Some(id) = task.local_ref.as_deref().and_then(|r| r.parse::<i64>().ok()) else { return Ok(()) };
        for field in ["title", "description"] {
            if let Some(value) = changes.get(field) {
                sqlx::query(&format!("UPDATE workspace_tasks SET {field} = ? WHERE id = ?"))
                    .bind(value.as_str())
                    .bind(id)
                    .execute(self.pool.inner())
                    .await?;
            }
        }
        Ok(())
    }

    async fn core_todo_unassign(&self, task: &InboxTask) -> MeshResult<()> {
        let Some(id) = task.local_ref.as_deref().and_then(|r| r.parse::<i64>().ok()) else { return Ok(()) };
        sqlx::query("UPDATE workspace_tasks SET status = 'archived' WHERE id = ?").bind(id).execute(self.pool.inner()).await?;
        Ok(())
    }
}

/// `seq_in` as stored: an empty map is `[]` like PHP encodes an empty array.
fn seq_json(seq: &Map<String, Value>) -> String {
    if seq.is_empty() { "[]".into() } else { Value::Object(seq.clone()).to_string() }
}

fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(map.into_iter().filter(|(_, v)| !v.is_null()).collect()),
        other => other,
    }
}
