//! Agent threads: bounded multi-turn conversations in one project, with turn and wall-clock caps.

use crate::AgentMesh;
use crate::cards::APP;
use crate::error::MeshResult;
use crate::project_ref::ProjectRef;
use crate::support::{db_now, is_corr_id, parse_db_time, row_json, truncate};
use chrono::Utc;
use serde_json::{Value, json};
use sqlx::Row;
use sqlx::sqlite::SqliteRow;

pub const THREAD_ASK: &str = "thread.ask";
pub const THREAD_OPEN: &str = "agent.thread_open";
pub const THREAD_CLOSE: &str = "agent.thread_close";
pub const LIVE_PER_PEER: i64 = 3;
pub const MAX_TURNS_CAP: i64 = 100;
pub const MAX_WALL_CAP: i64 = 86400;
pub const CLOSE_REASONS: [&str; 7] = ["done", "max_turns", "max_wall", "budget", "rate", "stopped", "policy"];
pub const TEXT_MAX: usize = 20000;

#[derive(Debug, Clone, PartialEq)]
pub struct AgentThread {
    pub id: i64,
    pub thread_id: String,
    pub role: String,
    pub opener: String,
    pub project_key: String,
    pub project_ref: Value,
    pub participants: Vec<String>,
    pub topic: String,
    pub max_turns: i64,
    pub max_wall_s: i64,
    pub materials_ref: Option<String>,
    pub state: String,
    pub close_reason: Option<String>,
    pub turns: i64,
    pub pending_actions: i64,
    pub first_turn_at: Option<String>,
    pub waiting_since: Option<String>,
    pub waited_seconds: i64,
}

impl AgentThread {
    pub(crate) fn from_row(row: &SqliteRow) -> Self {
        let json = |name: &str| row.try_get::<String, _>(name).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        Self {
            id: row.try_get("id").unwrap_or(0),
            thread_id: row.try_get("thread_id").unwrap_or_default(),
            role: row.try_get("role").unwrap_or_default(),
            opener: row.try_get("opener").unwrap_or_default(),
            project_key: row.try_get("project_key").unwrap_or_default(),
            project_ref: json("project_ref"),
            participants: json("participants").as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
            max_turns: row.try_get("max_turns").unwrap_or(0),
            max_wall_s: row.try_get("max_wall_s").unwrap_or(0),
            materials_ref: row.try_get("materials_ref").unwrap_or(None),
            state: row.try_get("state").unwrap_or_default(),
            topic: row.try_get("topic").unwrap_or_default(),
            close_reason: row.try_get("close_reason").unwrap_or(None),
            turns: row.try_get("turns").unwrap_or(0),
            pending_actions: row.try_get("pending_actions").unwrap_or(0),
            first_turn_at: row.try_get("first_turn_at").unwrap_or(None),
            waiting_since: row.try_get("waiting_since").unwrap_or(None),
            waited_seconds: row.try_get("waited_seconds").unwrap_or(0),
        }
    }

    #[must_use]
    pub fn participant_endpoints(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for p in &self.participants {
            let endpoint = p.rsplit('@').next().unwrap_or_default().to_string();
            if !out.contains(&endpoint) {
                out.push(endpoint);
            }
        }
        out
    }

    /// Endpoints this node accepts turns from in this thread.
    #[must_use]
    pub fn allowed_senders(&self) -> Vec<String> {
        if self.role == "participant" {
            let mut out = vec![self.opener.clone()];
            out.extend(self.participant_endpoints().into_iter().filter(|e| *e != self.opener));
            out
        } else {
            self.participant_endpoints()
        }
    }

    #[must_use]
    pub fn project(&self) -> Option<ProjectRef> {
        ProjectRef::try_from_value(&self.project_ref)
    }

    /// Wall time used so far, without the time spent waiting for an approval.
    #[must_use]
    pub fn wall_seconds(&self) -> i64 {
        let Some(first) = self.first_turn_at.as_deref().and_then(parse_db_time) else { return 0 };
        let now = Utc::now();
        let waiting = self.waiting_since.as_deref().and_then(parse_db_time).map_or(0, |w| (now - w).num_seconds());
        ((now - first).num_seconds() - self.waited_seconds - waiting).max(0)
    }
}

/// `agent@endpoint` list, 1..16 entries, deduplicated.
pub(crate) fn normalize_participants(value: Option<&Value>) -> Option<Vec<String>> {
    let list = value?.as_array()?;
    if list.is_empty() || list.len() > 16 {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for p in list {
        let p = p.as_str()?;
        let (agent, endpoint) = p.rsplit_once('@')?;
        let mut bytes = agent.bytes();
        let agent_ok = agent.len() <= 64
            && matches!(bytes.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
            && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
        if !agent_ok || !ProjectRef::is_endpoint_id(endpoint) {
            return None;
        }
        if !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    Some(out)
}

fn normalize_caps(value: Option<&Value>) -> Option<(i64, i64)> {
    let caps = value?.as_object()?;
    let turns = caps.get("max_turns")?.as_i64().filter(|t| (1..=MAX_TURNS_CAP).contains(t))?;
    let wall = caps.get("max_wall_s")?.as_i64().filter(|w| (1..=MAX_WALL_CAP).contains(w))?;
    Some((turns, wall))
}

impl AgentMesh {
    /// # Errors
    /// Database failures.
    pub async fn thread_find(&self, id: i64) -> MeshResult<Option<AgentThread>> {
        let row = sqlx::query("SELECT * FROM agent_threads WHERE id = ?").bind(id).fetch_optional(self.pool.inner()).await?;
        Ok(row.as_ref().map(AgentThread::from_row))
    }

    /// The thread with that id in which `sender` may send turns to this node.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_for_sender(&self, thread_id: &str, sender: &str) -> MeshResult<Option<AgentThread>> {
        let rows = sqlx::query("SELECT * FROM agent_threads WHERE thread_id = ?").bind(thread_id).fetch_all(self.pool.inner()).await?;
        let mut threads: Vec<AgentThread> = rows.iter().map(AgentThread::from_row).collect();
        threads.sort_by_key(|t| i32::from(t.opener != sender));
        Ok(threads.into_iter().find(|t| t.allowed_senders().iter().any(|s| s == sender)))
    }

    /// Accepts `agent.thread_open`: `stored`, `malformed`, `not_member`, `not_participant`, `rate` or `duplicate`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_receive_open(&self, sender: &str, data: &Value) -> MeshResult<&'static str> {
        let thread_id = data.get("thread_id").and_then(Value::as_str).filter(|t| is_corr_id(t));
        let project = data.get("project_ref").and_then(ProjectRef::try_from_value);
        let participants = normalize_participants(data.get("participants"));
        let caps = normalize_caps(data.get("caps"));
        let topic = match data.get("topic") {
            None => Some(String::new()),
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => None,
        };
        let materials = match data.get("materials_ref") {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(s)) if s.len() <= 200 => Some(Some(s.clone())),
            Some(_) => None,
        };
        let (Some(thread_id), Some(project), Some(participants), Some((max_turns, max_wall)), Some(topic), Some(materials)) =
            (thread_id, project, participants, caps, topic, materials)
        else {
            return Ok("malformed");
        };
        if !self.limits.minute(sender) {
            return Ok("rate");
        }
        let me = self.self_id();
        let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_threads WHERE opener = ? AND thread_id = ?")
            .bind(sender)
            .bind(thread_id)
            .fetch_one(self.pool.inner())
            .await?;
        if exists > 0 {
            return Ok("duplicate");
        }
        if !self.is_member(sender, &project).await? || !self.is_member(&me, &project).await? {
            return Ok("not_member");
        }
        if !participants.iter().any(|p| p.rsplit('@').next() == Some(me.as_str())) {
            return Ok("not_participant");
        }

        let inserted = sqlx::query(
            "INSERT INTO agent_threads (thread_id, role, opener, project_key, project_ref, participants, topic, max_turns, max_wall_s,
             materials_ref, state, created_at, updated_at) VALUES (?, 'participant', ?, ?, ?, ?, ?, ?, ?, ?, 'live', ?, ?)",
        )
        .bind(thread_id)
        .bind(sender)
        .bind(project.key())
        .bind(project.to_value().to_string())
        .bind(json!(participants).to_string())
        .bind(truncate(&topic, 200))
        .bind(max_turns)
        .bind(max_wall)
        .bind(materials)
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;

        if self.threads_active_from(sender).await? > LIVE_PER_PEER {
            if let Some(thread) = self.thread_find(inserted.last_insert_rowid()).await? {
                self.thread_close(&thread, "rate").await?;
            }
            return Ok("rate");
        }
        Ok("stored")
    }

    /// Whether a turn may be answered; `held` means the thread waits for an approval.
    /// Verdicts: `answer`, `held`, `closed`, `no_thread`, `not_participant`, `wrong_project`, `stale_turn`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_admit_turn(
        &self,
        sender: &str,
        thread_id: &str,
        turn: Option<i64>,
        project: &ProjectRef,
        kind: &str,
    ) -> MeshResult<(&'static str, Option<AgentThread>)> {
        let any: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_threads WHERE thread_id = ?").bind(thread_id).fetch_one(self.pool.inner()).await?;
        if any == 0 {
            return Ok(("no_thread", None));
        }
        let Some(thread) = self.thread_for_sender(thread_id, sender).await? else { return Ok(("not_participant", None)) };
        if thread.project_key != project.key() {
            return Ok(("wrong_project", Some(thread)));
        }
        if kind == "ask"
            && let Some(turn) = turn
        {
            let last: Option<i64> = sqlx::query_scalar("SELECT MAX(turn) FROM agent_inbound WHERE sender = ? AND agent_thread_id = ?")
                .bind(sender)
                .bind(thread.id)
                .fetch_one(self.pool.inner())
                .await?;
            if turn <= last.unwrap_or(0) {
                return Ok(("stale_turn", Some(thread)));
            }
        }
        if thread.state == "closed" {
            return Ok(("closed", Some(thread)));
        }
        if thread.role == "participant" {
            if let Some(reason) = self.thread_cap_reason(&thread) {
                self.thread_close(&thread, reason).await?;
                return Ok(("closed", self.thread_find(thread.id).await?));
            }
            if thread.state == "waiting" && kind == "ask" {
                return Ok(("held", Some(thread)));
            }
            if thread.first_turn_at.is_none() {
                sqlx::query("UPDATE agent_threads SET first_turn_at = ?, updated_at = ? WHERE id = ?")
                    .bind(db_now())
                    .bind(db_now())
                    .bind(thread.id)
                    .execute(self.pool.inner())
                    .await?;
            }
        }
        Ok(("answer", Some(thread)))
    }

    /// Counts an answered turn and closes a participant's thread once it used its last turn.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_turn_answered(&self, thread: &AgentThread, turn: i64, sender: &str, capability: &str, status: &str, text: &str) -> MeshResult<()> {
        self.thread_record_turn(thread.id, turn, sender, "in", Some(capability), status, Some(text)).await?;
        if thread.role != "participant" {
            return Ok(());
        }
        sqlx::query("UPDATE agent_threads SET turns = turns + 1, updated_at = ? WHERE id = ?")
            .bind(db_now())
            .bind(thread.id)
            .execute(self.pool.inner())
            .await?;
        if let Some(fresh) = self.thread_find(thread.id).await?
            && fresh.turns >= fresh.max_turns
        {
            self.thread_close(&fresh, "max_turns").await?;
        }
        Ok(())
    }

    /// One more (or one fewer) action of this thread waits for the owner; the thread is `waiting` while any does.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_set_waiting(&self, thread: &AgentThread, waiting: bool) -> MeshResult<()> {
        let _guard = self.thread_lock.lock().await;
        let Some(row) = self.thread_find(thread.id).await? else { return Ok(()) };
        let pending = (row.pending_actions + if waiting { 1 } else { -1 }).max(0);
        let (mut state, mut since, mut waited) = (row.state.clone(), row.waiting_since.clone(), row.waited_seconds);
        if row.state != "closed" && pending > 0 && row.state != "waiting" {
            state = "waiting".into();
            since = Some(db_now());
        } else if row.state == "waiting" && pending == 0 {
            let secs = row.waiting_since.as_deref().and_then(parse_db_time).map_or(0, |w| (Utc::now() - w).num_seconds());
            state = "live".into();
            since = None;
            waited += secs;
        }
        sqlx::query("UPDATE agent_threads SET pending_actions = ?, state = ?, waiting_since = ?, waited_seconds = ?, updated_at = ? WHERE id = ?")
            .bind(pending)
            .bind(state)
            .bind(since)
            .bind(waited)
            .bind(db_now())
            .bind(row.id)
            .execute(self.pool.inner())
            .await?;
        Ok(())
    }

    /// Closes locally and tells the other side; `stopped` is the owner's stop button.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_close(&self, thread: &AgentThread, reason: &str) -> MeshResult<()> {
        if !CLOSE_REASONS.contains(&reason) || thread.state == "closed" {
            return Ok(());
        }
        self.thread_mark_closed(thread.id, reason).await?;

        let me = self.self_id();
        let mut recipients = if thread.role == "opener" { Vec::new() } else { vec![thread.opener.clone()] };
        recipients.extend(thread.participant_endpoints());
        let mut seen = Vec::new();
        for endpoint in recipients {
            if endpoint == me || seen.contains(&endpoint) {
                continue;
            }
            let payload = json!({ "thread_id": thread.thread_id, "reason": reason });
            if let Err(error) = self.node.send(&endpoint, APP, THREAD_CLOSE, &format!("thread_close:{}", thread.thread_id), &payload).await {
                tracing::debug!(%error, "agent mesh: thread close not sent");
            }
            seen.push(endpoint);
        }
        Ok(())
    }

    async fn thread_mark_closed(&self, id: i64, reason: &str) -> MeshResult<()> {
        sqlx::query("UPDATE agent_threads SET state = 'closed', close_reason = ?, waiting_since = NULL, updated_at = ? WHERE id = ?")
            .bind(reason)
            .bind(db_now())
            .bind(id)
            .execute(self.pool.inner())
            .await?;
        // ThreadClosed: every turn the thread still held is answered `closed`
        if let Some(thread) = self.thread_find(id).await? {
            self.close_held(&thread).await?;
        }
        Ok(())
    }

    /// # Errors
    /// Database failures.
    pub async fn thread_stop(&self, id: i64) -> MeshResult<bool> {
        let Some(thread) = self.thread_find(id).await?.filter(|t| t.state != "closed") else { return Ok(false) };
        self.thread_close(&thread, "stopped").await?;
        Ok(true)
    }

    /// `closed` or `ignored`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_receive_close(&self, sender: &str, data: &Value) -> MeshResult<&'static str> {
        let thread_id = data.get("thread_id").and_then(Value::as_str);
        let reason = data.get("reason").and_then(Value::as_str).filter(|r| CLOSE_REASONS.contains(r));
        let (Some(thread_id), Some(reason)) = (thread_id, reason) else { return Ok("ignored") };
        let thread = match self.thread_for_sender(thread_id, sender).await? {
            Some(t) => Some(t),
            None => sqlx::query("SELECT * FROM agent_threads WHERE thread_id = ? AND opener = ? LIMIT 1")
                .bind(thread_id)
                .bind(sender)
                .fetch_optional(self.pool.inner())
                .await?
                .as_ref()
                .map(AgentThread::from_row),
        };
        let Some(thread) = thread.filter(|t| t.state != "closed") else { return Ok("ignored") };
        self.thread_mark_closed(thread.id, reason).await?;
        Ok("closed")
    }

    /// Closes participant threads past their wall clock.
    ///
    /// # Errors
    /// Database failures.
    pub async fn threads_close_expired(&self) -> MeshResult<usize> {
        let rows = sqlx::query("SELECT * FROM agent_threads WHERE role = 'participant' AND state = 'live' AND first_turn_at IS NOT NULL")
            .fetch_all(self.pool.inner())
            .await?;
        let mut closed = 0;
        for thread in rows.iter().map(AgentThread::from_row) {
            if thread.wall_seconds() > thread.max_wall_s {
                self.thread_close(&thread, "max_wall").await?;
                closed += 1;
            }
        }
        Ok(closed)
    }

    /// # Errors
    /// Database failures.
    #[allow(clippy::too_many_arguments)]
    pub async fn thread_record_turn(
        &self,
        thread_id: i64,
        turn: i64,
        sender: &str,
        direction: &str,
        capability: Option<&str>,
        status: &str,
        text: Option<&str>,
    ) -> MeshResult<()> {
        sqlx::query(
            "INSERT INTO agent_thread_turns (agent_thread_id, turn, sender, direction, capability, status, text, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(agent_thread_id, turn, sender, direction) DO UPDATE SET status = excluded.status, text = excluded.text",
        )
        .bind(thread_id)
        .bind(turn)
        .bind(sender)
        .bind(direction)
        .bind(capability)
        .bind(status)
        .bind(text.map(|t| truncate(t, TEXT_MAX)))
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        Ok(())
    }

    async fn threads_active_from(&self, opener: &str) -> MeshResult<i64> {
        Ok(sqlx::query_scalar(
            "SELECT COUNT(*) FROM agent_threads WHERE role = 'participant' AND opener = ? AND (state = 'live' OR (state = 'waiting'
             AND EXISTS (SELECT 1 FROM agent_inbound WHERE agent_inbound.agent_thread_id = agent_threads.id AND agent_inbound.state = 'held')))",
        )
        .bind(opener)
        .fetch_one(self.pool.inner())
        .await?)
    }

    #[must_use]
    pub fn thread_cap_reason(&self, thread: &AgentThread) -> Option<&'static str> {
        if thread.turns + 1 > thread.max_turns {
            return Some("max_turns");
        }
        (thread.first_turn_at.is_some() && thread.wall_seconds() > thread.max_wall_s).then_some("max_wall")
    }

    /// Threads newest first, optionally one state, as the owner UI lists them.
    ///
    /// # Errors
    /// Database failures.
    pub async fn threads_list(&self, state: Option<&str>) -> MeshResult<Vec<Value>> {
        let rows = match state.filter(|s| matches!(*s, "live" | "waiting" | "closed")) {
            Some(state) => {
                sqlx::query("SELECT * FROM agent_threads WHERE state = ? ORDER BY updated_at DESC LIMIT 200").bind(state).fetch_all(self.pool.inner()).await?
            }
            None => sqlx::query("SELECT * FROM agent_threads ORDER BY updated_at DESC LIMIT 200").fetch_all(self.pool.inner()).await?,
        };
        Ok(rows.iter().map(thread_json).collect())
    }

    /// `{thread, turns}` or `None`.
    ///
    /// # Errors
    /// Database failures.
    pub async fn thread_show(&self, id: i64) -> MeshResult<Option<Value>> {
        let Some(row) = sqlx::query("SELECT * FROM agent_threads WHERE id = ?").bind(id).fetch_optional(self.pool.inner()).await? else {
            return Ok(None);
        };
        let turns = sqlx::query("SELECT * FROM agent_thread_turns WHERE agent_thread_id = ? ORDER BY turn, id")
            .bind(id)
            .fetch_all(self.pool.inner())
            .await?;
        // `DB::table` rows: raw columns, timestamps as stored
        let turns: Vec<Value> = turns
            .iter()
            .map(|r| {
                let mut m = row_json(r, &[], &[], &[]);
                if let Ok(Some(at)) = r.try_get::<Option<String>, _>("created_at") {
                    m.insert("created_at".into(), json!(at));
                }
                Value::Object(m)
            })
            .collect();
        Ok(Some(json!({ "thread": thread_json(&row), "turns": turns })))
    }
}

fn thread_json(row: &SqliteRow) -> Value {
    Value::Object(row_json(row, &["project_ref", "participants"], &["first_turn_at", "waiting_since"], &[]))
}
