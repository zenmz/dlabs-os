//! Core-held membership per project; packages only publish it, the policy reads only this.

use crate::AgentMesh;
use crate::error::{AgentMeshError, MeshResult};
use crate::project_ref::ProjectRef;
use crate::support::{db_now, truncate};
use serde_json::{Value, json};
use sqlx::Row;
use std::collections::HashSet;

pub const APP: &str = "droster";
pub const TYPE: &str = "roster";
pub const MAX_MEMBERS: usize = 500;
pub const TITLE_MAX: usize = 255;
pub const REPO_HINT_MAX: usize = 512;
pub const DISPLAY_NAME_MAX: usize = 120;

/// One stored roster version.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentRoster {
    pub project: ProjectRef,
    pub version: i64,
    pub title: String,
    pub repo_hint: Option<String>,
    pub members: Vec<Value>,
}

impl AgentRoster {
    /// The creator plus every member, unique.
    #[must_use]
    pub fn member_ids(&self) -> Vec<String> {
        member_ids(&self.project.creator, &self.members)
    }
}

fn member_ids(creator: &str, members: &[Value]) -> Vec<String> {
    let mut ids = vec![creator.to_string()];
    for id in members.iter().filter_map(|m| m["endpoint_id"].as_str()) {
        if !ids.iter().any(|x| x == id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// Outcome of a publish: the new version and who got it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub version: i64,
    pub sent: Vec<String>,
    pub failed: Vec<String>,
}

/// `[{endpoint_id, display_name}]` deduplicated by id, or `None` when anything is malformed.
fn normalize_members(members: Option<&Value>) -> Option<Vec<Value>> {
    let list = members?.as_array()?;
    if list.len() > MAX_MEMBERS {
        return None;
    }
    let mut out: Vec<Value> = Vec::new();
    for member in list {
        let id = member.get("endpoint_id")?.as_str().filter(|id| ProjectRef::is_endpoint_id(id))?;
        let name = match member.get("display_name") {
            None | Some(Value::Null) => "",
            Some(Value::String(s)) => s.as_str(),
            Some(_) => return None,
        };
        let entry = json!({ "endpoint_id": id, "display_name": truncate(name, DISPLAY_NAME_MAX) });
        match out.iter_mut().find(|m| m["endpoint_id"] == id) {
            Some(existing) => *existing = entry,
            None => out.push(entry),
        }
    }
    Some(out)
}

impl AgentMesh {
    /// # Errors
    /// Database failures.
    pub async fn roster_find(&self, project: &ProjectRef) -> MeshResult<Option<AgentRoster>> {
        let row = sqlx::query("SELECT version, title, repo_hint, members FROM agent_rosters WHERE project_key = ?")
            .bind(project.key())
            .fetch_optional(self.pool.inner())
            .await?;
        Ok(row.map(|r| AgentRoster {
            project: project.clone(),
            version: r.try_get("version").unwrap_or(0),
            title: r.try_get("title").unwrap_or_default(),
            repo_hint: r.try_get("repo_hint").unwrap_or(None),
            members: r
                .try_get::<String, _>("members")
                .ok()
                .and_then(|m| serde_json::from_str(&m).ok())
                .unwrap_or_default(),
        }))
    }

    /// # Errors
    /// Database failures.
    pub async fn rosters(&self) -> MeshResult<Vec<AgentRoster>> {
        let rows = sqlx::query("SELECT provider, uid, creator, version, title, repo_hint, members FROM agent_rosters ORDER BY title")
            .fetch_all(self.pool.inner())
            .await?;
        Ok(rows
            .iter()
            .filter_map(|r| {
                let project = ProjectRef::new(
                    &r.try_get::<String, _>("provider").ok()?,
                    &r.try_get::<String, _>("uid").ok()?,
                    &r.try_get::<String, _>("creator").ok()?,
                )?;
                Some(AgentRoster {
                    project,
                    version: r.try_get("version").unwrap_or(0),
                    title: r.try_get("title").unwrap_or_default(),
                    repo_hint: r.try_get("repo_hint").unwrap_or(None),
                    members: r
                        .try_get::<String, _>("members")
                        .ok()
                        .and_then(|m| serde_json::from_str(&m).ok())
                        .unwrap_or_default(),
                })
            })
            .collect())
    }

    /// # Errors
    /// Database failures.
    pub async fn is_member(&self, endpoint_id: &str, project: &ProjectRef) -> MeshResult<bool> {
        Ok(self.roster_find(project).await?.is_some_and(|r| r.member_ids().iter().any(|id| id == endpoint_id)))
    }

    /// Projects this node and `endpoint_id` both belong to.
    ///
    /// # Errors
    /// Database failures.
    pub async fn shared_projects(&self, endpoint_id: &str) -> MeshResult<Vec<ProjectRef>> {
        let me = self.self_id();
        if me.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .rosters()
            .await?
            .into_iter()
            .filter(|r| {
                let ids = r.member_ids();
                ids.iter().any(|id| id == endpoint_id) && ids.contains(&me)
            })
            .map(|r| r.project)
            .collect())
    }

    /// # Errors
    /// Database failures.
    pub async fn members_of(&self, project: &ProjectRef) -> MeshResult<Vec<Value>> {
        Ok(self.roster_find(project).await?.map(|r| r.members).unwrap_or_default())
    }

    /// # Errors
    /// Database failures.
    pub async fn repo_of(&self, project: &ProjectRef) -> MeshResult<Option<String>> {
        Ok(self.roster_find(project).await?.and_then(|r| r.repo_hint).filter(|h| !h.is_empty()))
    }

    /// Whether `endpoint_id` shares any project with this node, from the in-memory roster cache (for synchronous gates).
    #[must_use]
    pub fn shares_any_project(&self, endpoint_id: &str) -> bool {
        let me = self.self_id();
        !me.is_empty()
            && self
                .roster_cache
                .read()
                .is_ok_and(|c| c.values().any(|ids| ids.iter().any(|id| id == endpoint_id) && ids.contains(&me)))
    }

    pub(crate) async fn reload_roster_cache(&self) -> MeshResult<()> {
        let cache = self.rosters().await?.into_iter().map(|r| (r.project.key(), r.member_ids())).collect();
        if let Ok(mut current) = self.roster_cache.write() {
            *current = cache;
        }
        Ok(())
    }

    /// Publishes a new roster version from this node; only the project's creator may.
    /// It goes to every member and to every endpoint this version removes.
    ///
    /// # Errors
    /// `Invalid` when this node is not the creator or the members are malformed.
    pub async fn roster_publish(&self, project: &ProjectRef, title: &str, repo_hint: Option<&str>, members: &Value) -> MeshResult<Published> {
        let me = self.self_id();
        if me.is_empty() || me != project.creator {
            return Err(AgentMeshError::Invalid("Only the project creator can publish its roster.".into()));
        }
        let members = normalize_members(Some(members)).ok_or_else(|| AgentMeshError::Invalid("Roster members are malformed.".into()))?;
        let title = truncate(title, TITLE_MAX);
        let repo_hint = repo_hint.map(|h| truncate(h, REPO_HINT_MAX));

        let _guard = self.roster_lock.lock().await;
        let current = self.roster_find(project).await?;
        let version = current.as_ref().map_or(0, |r| r.version) + 1;
        let previous = current.map(|r| r.member_ids()).unwrap_or_default();
        self.roster_store(project, version, &title, repo_hint.as_deref(), &members).await?;
        drop(_guard);

        let now: Vec<String> = members.iter().filter_map(|m| m["endpoint_id"].as_str().map(str::to_string)).collect();
        let mut recipients: Vec<String> = Vec::new();
        for id in now.iter().chain(previous.iter()) {
            if *id != me && !recipients.contains(id) {
                recipients.push(id.clone());
            }
        }
        let payload = json!({
            "project_ref": project.to_value(),
            "version": version,
            "title": title,
            "repo_hint": repo_hint,
            "members": members,
        });
        let (mut sent, mut failed) = (Vec::new(), Vec::new());
        let id = format!("roster:{}:{version}", project.key());
        for recipient in recipients {
            match self.node.send(&recipient, APP, TYPE, &id, &payload).await {
                Ok(()) => sent.push(recipient),
                Err(_) => failed.push(recipient),
            }
        }

        let mut after = vec![project.creator.clone()];
        after.extend(now);
        self.roster_changed(project, &previous, &after).await;
        Ok(Published { version, sent, failed })
    }

    /// Applies an inbound roster; the caller has verified `sender` through the kernel.
    /// Returns `stored`, `not_creator`, `stale` or `malformed`.
    ///
    /// # Errors
    /// Database failures (the frame is replayed).
    pub async fn roster_receive(&self, sender: &str, payload: &Value) -> MeshResult<&'static str> {
        let Some(obj) = payload.as_object() else { return Ok("malformed") };
        let project = obj.get("project_ref").and_then(ProjectRef::try_from_value);
        let version = obj.get("version").and_then(Value::as_i64);
        let members = normalize_members(obj.get("members"));
        let repo_hint = match obj.get("repo_hint") {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => None,
        };
        let title = match obj.get("title") {
            None => Some(String::new()),
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => None,
        };
        let (Some(project), Some(version), Some(members), Some(repo_hint), Some(title)) = (project, version, members, repo_hint, title) else {
            return Ok("malformed");
        };
        if version < 1 {
            return Ok("malformed");
        }
        if sender != project.creator {
            return Ok("not_creator");
        }

        let guard = self.roster_lock.lock().await;
        let current = self.roster_find(&project).await?;
        if current.as_ref().is_some_and(|c| version <= c.version) {
            return Ok("stale");
        }
        let previous = current.map(|r| r.member_ids()).unwrap_or_default();
        self.roster_store(&project, version, &truncate(&title, TITLE_MAX), repo_hint.as_deref(), &members).await?;
        drop(guard);

        let after = member_ids(&project.creator, &members);
        self.roster_changed(&project, &previous, &after).await;
        Ok("stored")
    }

    async fn roster_store(&self, project: &ProjectRef, version: i64, title: &str, repo_hint: Option<&str>, members: &[Value]) -> MeshResult<()> {
        sqlx::query(
            "INSERT INTO agent_rosters (project_key, provider, uid, creator, version, title, repo_hint, members, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(project_key) DO UPDATE SET version = excluded.version, title = excluded.title,
             repo_hint = excluded.repo_hint, members = excluded.members, updated_at = excluded.updated_at",
        )
        .bind(project.key())
        .bind(&project.provider)
        .bind(&project.uid)
        .bind(&project.creator)
        .bind(version)
        .bind(title)
        .bind(repo_hint.map(|h| truncate(h, REPO_HINT_MAX)))
        .bind(Value::Array(members.to_vec()).to_string())
        .bind(db_now())
        .bind(db_now())
        .execute(self.pool.inner())
        .await?;
        self.reload_roster_cache().await
    }

    /// `RosterChanged`: forget cards of peers that share nothing any more, announce cards to newcomers.
    async fn roster_changed(&self, project: &ProjectRef, before: &[String], after: &[String]) {
        let after: Vec<String> = after.iter().fold(Vec::new(), |mut acc, id| {
            if !acc.contains(id) {
                acc.push(id.clone());
            }
            acc
        });
        let before_set: HashSet<&String> = before.iter().collect();
        let after_set: HashSet<&String> = after.iter().collect();
        let added: Vec<String> = after.iter().filter(|id| !before_set.contains(id)).cloned().collect();
        let removed: Vec<String> = before.iter().filter(|id| !after_set.contains(id)).cloned().collect();
        if let Err(error) = self.announce_on_roster_change(project, &added, &removed).await {
            tracing::warn!(%error, "agent mesh: announcing cards after a roster change failed");
        }
    }
}
