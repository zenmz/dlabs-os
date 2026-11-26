//! Agent cards between peers: storing the cards members announce, and announcing this node's own cards.

use crate::AgentMesh;
use crate::error::MeshResult;
use crate::project_ref::ProjectRef;
use crate::registry::{ASYNC_MAX_MINUTES, is_capability_id};
use crate::support::{db_now, uuid};
use serde_json::{Value, json};

pub const APP: &str = "dagent";
pub const CARD: &str = "agent.card";
pub const MAX_CAPABILITIES: usize = 64;
pub const MAX_AGENTS_PER_PEER: i64 = 32;
pub const RETRY_MINUTES: i64 = 10;
const STATE_KEY: &str = "agent_mesh_announced_cards";

fn is_agent_slug(agent: &str) -> bool {
    let mut bytes = agent.bytes();
    agent.len() <= 64
        && matches!(bytes.next(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn unique(list: impl IntoIterator<Item = String>) -> Vec<String> {
    list.into_iter().fold(Vec::new(), |mut acc, id| {
        if !acc.contains(&id) {
            acc.push(id);
        }
        acc
    })
}

impl AgentMesh {
    /// Stores one announced card; `stored`, `malformed` or `over_limit`. An empty card removes the agent.
    ///
    /// # Errors
    /// Database failures.
    pub async fn peer_cards_store(&self, endpoint_id: &str, payload: &Value) -> MeshResult<&'static str> {
        let agent = payload.get("agent").and_then(Value::as_str).filter(|a| is_agent_slug(a));
        let caps = payload.get("capabilities").and_then(Value::as_array).filter(|c| c.len() <= MAX_CAPABILITIES);
        let (Some(agent), Some(caps)) = (agent, caps) else { return Ok("malformed") };

        let mut clean: Vec<Value> = Vec::new();
        for cap in caps {
            let id = cap.get("id").and_then(Value::as_str);
            let mode = cap.get("mode").and_then(Value::as_str).filter(|m| matches!(*m, "read" | "action"));
            let model = cap.get("model").and_then(Value::as_bool);
            let (Some(id), Some(mode), Some(model)) = (id, mode, model) else { return Ok("malformed") };
            if !id.starts_with(&format!("{agent}.")) || id.len() > 128 || !is_capability_id(id) {
                return Ok("malformed");
            }
            // an out-of-range limit drops only that capability, so one bad entry does not hide the peer's others
            let asynch = match cap.get("async_max_minutes") {
                None | Some(Value::Null) => None,
                Some(v) => match v.as_u64().filter(|m| (1..=u64::from(ASYNC_MAX_MINUTES)).contains(m)) {
                    Some(m) => Some(m),
                    None => continue,
                },
            };
            let mut entry = json!({ "id": id, "mode": mode, "model": model });
            if let (Some(minutes), "action") = (asynch, mode) {
                entry["async_max_minutes"] = json!(minutes);
            }
            match clean.iter_mut().find(|c| c["id"] == id) {
                Some(existing) => *existing = entry,
                None => clean.push(entry),
            }
        }

        if clean.is_empty() {
            sqlx::query("DELETE FROM agent_peer_cards WHERE endpoint_id = ? AND agent = ?")
                .bind(endpoint_id)
                .bind(agent)
                .execute(self.pool.inner())
                .await?;
            return Ok("stored");
        }
        let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_peer_cards WHERE endpoint_id = ? AND agent = ?")
            .bind(endpoint_id)
            .bind(agent)
            .fetch_one(self.pool.inner())
            .await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM agent_peer_cards WHERE endpoint_id = ?")
            .bind(endpoint_id)
            .fetch_one(self.pool.inner())
            .await?;
        if exists == 0 && count >= MAX_AGENTS_PER_PEER {
            return Ok("over_limit");
        }
        sqlx::query(
            "INSERT INTO agent_peer_cards (endpoint_id, agent, capabilities, created_at, updated_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT(endpoint_id, agent) DO UPDATE SET capabilities = excluded.capabilities, updated_at = excluded.updated_at",
        )
        .bind(endpoint_id)
        .bind(agent)
        .bind(Value::Array(clean).to_string())
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        Ok("stored")
    }

    /// `{agent: [capability]}` a peer announced.
    ///
    /// # Errors
    /// Database failures.
    pub async fn peer_cards_of(&self, endpoint_id: &str) -> MeshResult<serde_json::Map<String, Value>> {
        let rows: Vec<(String, String)> = sqlx::query_as("SELECT agent, capabilities FROM agent_peer_cards WHERE endpoint_id = ? ORDER BY agent")
            .bind(endpoint_id)
            .fetch_all(self.pool.inner())
            .await?;
        Ok(rows.into_iter().map(|(agent, caps)| (agent, serde_json::from_str(&caps).unwrap_or(Value::Null))).collect())
    }

    /// # Errors
    /// Database failures.
    pub async fn peer_cards_forget(&self, endpoint_id: &str) -> MeshResult<()> {
        sqlx::query("DELETE FROM agent_peer_cards WHERE endpoint_id = ?").bind(endpoint_id).execute(self.pool.inner()).await?;
        Ok(())
    }

    /// Every endpoint sharing a roster with this node.
    ///
    /// # Errors
    /// Database failures.
    pub async fn all_peers(&self) -> MeshResult<Vec<String>> {
        let me = self.self_id();
        if me.is_empty() {
            return Ok(Vec::new());
        }
        let mut peers = Vec::new();
        for roster in self.rosters().await? {
            let ids = roster.member_ids();
            if ids.contains(&me) {
                peers.extend(ids);
            }
        }
        Ok(unique(peers).into_iter().filter(|p| *p != me).collect())
    }

    /// Announces to everyone when the registered cards changed; otherwise retries only the peers a previous
    /// announcement could not reach, at most every 10 minutes.
    ///
    /// # Errors
    /// Database failures.
    pub async fn announce_if_changed(&self) -> MeshResult<bool> {
        let state = self.json_setting(STATE_KEY).await?;
        if state["fingerprint"].as_str() != Some(self.registry.fingerprint().as_str()) {
            self.announce_all().await?;
            return Ok(true);
        }
        let pending = strings(&state["pending"]);
        if pending.is_empty() || chrono::Utc::now().timestamp() < state["retry_after"].as_i64().unwrap_or(0) {
            return Ok(false);
        }
        let peers = self.all_peers().await?;
        let still: Vec<String> = pending.into_iter().filter(|p| peers.contains(p)).collect();
        let failed = if still.is_empty() { Vec::new() } else { self.announce_to(&still).await? };
        self.record_announce(&failed).await?;
        Ok(true)
    }

    /// Announces to every peer and records the new fingerprint; tombstones for removed agents keep going out.
    ///
    /// # Errors
    /// Database failures.
    pub async fn announce_all(&self) -> MeshResult<Vec<String>> {
        let mut state = self.json_setting(STATE_KEY).await?;
        let current: Vec<String> = self.registry.cards().into_iter().map(|c| c.agent).collect();
        let tombstones: Vec<String> = unique(strings(&state["tombstones"]).into_iter().chain(strings(&state["agents"])))
            .into_iter()
            .filter(|a| !current.contains(a))
            .collect();
        state["fingerprint"] = json!(self.registry.fingerprint());
        state["agents"] = json!(current);
        state["tombstones"] = json!(tombstones);
        self.put_setting(STATE_KEY, &state).await?;

        let peers = self.all_peers().await?;
        let failed = self.announce_to(&peers).await?;
        self.record_announce(&failed).await?;
        Ok(failed)
    }

    /// Sends the current cards, plus an empty card for each removed agent not yet delivered everywhere.
    ///
    /// # Errors
    /// Database failures.
    pub async fn announce_to(&self, recipients: &[String]) -> MeshResult<Vec<String>> {
        let me = self.self_id();
        let default_async = self.registry.default_async_minutes();
        let mut cards: Vec<Value> = self.registry.cards().iter().map(|c| c.announced(default_async)).collect();
        let state = self.json_setting(STATE_KEY).await?;
        let live: Vec<String> = cards.iter().filter_map(|c| c["agent"].as_str().map(str::to_string)).collect();
        let gone = unique(strings(&state["tombstones"]).into_iter().chain(strings(&state["agents"])));
        for agent in gone.into_iter().filter(|a| !live.contains(a)) {
            cards.push(json!({ "agent": agent, "capabilities": [] }));
        }

        let mut failed = Vec::new();
        for recipient in unique(recipients.iter().cloned()) {
            if recipient == me || recipient.is_empty() {
                continue;
            }
            for card in &cards {
                let id = format!("card:{}:{}", card["agent"].as_str().unwrap_or_default(), uuid());
                if self.node.send(&recipient, APP, CARD, &id, card).await.is_err() {
                    failed.push(recipient.clone());
                    break;
                }
            }
        }
        Ok(unique(failed))
    }

    async fn record_announce(&self, failed: &[String]) -> MeshResult<()> {
        let mut state = self.json_setting(STATE_KEY).await?;
        state["pending"] = json!(failed);
        state["retry_after"] =
            json!(if failed.is_empty() { 0 } else { (chrono::Utc::now() + chrono::Duration::minutes(RETRY_MINUTES)).timestamp() });
        if failed.is_empty() {
            state["tombstones"] = json!([]);
        }
        self.put_setting(STATE_KEY, &state).await
    }

    /// `RosterChanged`: forget cards of peers that share nothing any more; announce to newcomers (to all members when this node joined).
    ///
    /// # Errors
    /// Database failures.
    pub async fn announce_on_roster_change(&self, project: &ProjectRef, added: &[String], removed: &[String]) -> MeshResult<()> {
        for endpoint in removed {
            if self.shared_projects(endpoint).await?.is_empty() {
                self.peer_cards_forget(endpoint).await?;
                sqlx::query("DELETE FROM agent_scoped_tokens WHERE sender = ?").bind(endpoint).execute(self.pool.inner()).await?;
            }
        }
        let me = self.self_id();
        let recipients: Vec<String> = if added.contains(&me) {
            self.members_of(project).await?.iter().filter_map(|m| m["endpoint_id"].as_str().map(str::to_string)).collect()
        } else {
            added.to_vec()
        };
        if !recipients.is_empty() && self.is_member(&me, project).await? {
            let mut to = recipients;
            to.push(project.creator.clone());
            self.announce_to(&to).await?;
        }
        Ok(())
    }
}
