use super::member::RosterMember;
use crate::error::AgentMeshError;
use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

pub const APP: &str = "droster";
pub const TYPE: &str = "roster";
pub const MAX_MEMBERS: usize = 500;
pub const TITLE_MAX: usize = 255;
pub const REPO_HINT_MAX: usize = 512;

/// Stored project roster matching `agent_rosters` table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRoster {
    pub project_key: String,
    pub project_ref: ProjectRef,
    pub version: u64,
    pub title: String,
    pub repo_hint: Option<String>,
    pub members: Vec<RosterMember>,
}

impl AgentRoster {
    pub fn member_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.members.iter().map(|m| m.endpoint_id.clone()).collect();
        // Creator always counts as a member
        if !ids.contains(&self.project_ref.creator) {
            ids.push(self.project_ref.creator.clone());
        }
        ids
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishResult {
    pub version: u64,
    pub sent_to: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiveStatus {
    Stored,
    NotCreator,
    Stale,
    Malformed,
}

/// Project roster manager matching `App\AgentMesh\Roster\ProjectRoster`.
#[derive(Debug)]
pub struct ProjectRoster {
    self_id: String,
    rosters: RwLock<HashMap<String, AgentRoster>>,
}

impl ProjectRoster {
    pub fn new(self_id: impl Into<String>) -> Self {
        Self {
            self_id: self_id.into(),
            rosters: RwLock::new(HashMap::new()),
        }
    }

    pub fn self_id(&self) -> &str {
        &self.self_id
    }

    pub fn find(&self, project: &ProjectRef) -> Option<AgentRoster> {
        let key = project.key();
        self.rosters.read().ok()?.get(&key).cloned()
    }

    pub fn is_member(&self, endpoint_id: &str, project: &ProjectRef) -> bool {
        match self.find(project) {
            Some(roster) => roster.member_ids().iter().any(|id| id == endpoint_id),
            None => false,
        }
    }

    pub fn members_of(&self, project: &ProjectRef) -> Vec<RosterMember> {
        self.find(project).map(|r| r.members).unwrap_or_default()
    }

    pub fn repo_of(&self, project: &ProjectRef) -> Option<String> {
        self.find(project).and_then(|r| r.repo_hint)
    }

    pub fn shared_projects(&self, endpoint_id: &str) -> Vec<ProjectRef> {
        let map = match self.rosters.read() {
            Ok(m) => m,
            Err(_) => return Vec::new(),
        };

        let mut shared = Vec::new();
        for roster in map.values() {
            let ids = roster.member_ids();
            if ids.iter().any(|id| id == endpoint_id) && ids.iter().any(|id| id == &self.self_id) {
                shared.push(roster.project_ref.clone());
            }
        }
        shared
    }

    /// Publish a new roster version from this node; only the project's creator may.
    pub fn publish(
        &self,
        project: &ProjectRef,
        title: &str,
        repo_hint: Option<&str>,
        members: Vec<RosterMember>,
    ) -> Result<PublishResult, AgentMeshError> {
        if self.self_id != project.creator {
            return Err(AgentMeshError::Refused(
                "Only the project creator can publish its roster.".to_string(),
            ));
        }

        let mut title_trunc = title.to_string();
        if title_trunc.len() > TITLE_MAX {
            title_trunc.truncate(TITLE_MAX);
        }

        let repo_hint_trunc = repo_hint.map(|h| {
            let mut s = h.to_string();
            if s.len() > REPO_HINT_MAX {
                s.truncate(REPO_HINT_MAX);
            }
            s
        });

        // Deduplicate members, max 500
        let mut unique_members = Vec::new();
        let mut seen = HashSet::new();
        for m in members {
            if ProjectRef::is_endpoint_id(&m.endpoint_id) && seen.insert(m.endpoint_id.clone()) {
                unique_members.push(m);
                if unique_members.len() >= MAX_MEMBERS {
                    break;
                }
            }
        }

        let mut map = self
            .rosters
            .write()
            .map_err(|_| AgentMeshError::Internal("Lock poisoned".to_string()))?;

        let key = project.key();
        let current_version = map.get(&key).map(|r| r.version).unwrap_or(0);
        let version = current_version + 1;

        let roster = AgentRoster {
            project_key: key.clone(),
            project_ref: project.clone(),
            version,
            title: title_trunc,
            repo_hint: repo_hint_trunc,
            members: unique_members.clone(),
        };

        map.insert(key, roster);

        let sent_to: Vec<String> = unique_members
            .into_iter()
            .map(|m| m.endpoint_id)
            .filter(|id| id != &self.self_id)
            .collect();

        Ok(PublishResult { version, sent_to })
    }

    /// Apply an inbound roster; caller has verified `sender`.
    pub fn receive(&self, sender: &str, payload: &Value) -> ReceiveStatus {
        let obj = match payload.as_object() {
            Some(o) => o,
            None => return ReceiveStatus::Malformed,
        };

        let pref_val = match obj.get("project_ref") {
            Some(v) => v,
            None => return ReceiveStatus::Malformed,
        };

        let project: ProjectRef = match serde_json::from_value(pref_val.clone()) {
            Ok(p) => p,
            Err(_) => return ReceiveStatus::Malformed,
        };

        let version = match obj.get("version").and_then(|v| v.as_u64()) {
            Some(v) if v >= 1 => v,
            _ => return ReceiveStatus::Malformed,
        };

        let title: &str = obj.get("title").and_then(|v| v.as_str()).unwrap_or_default();

        let repo_hint = obj.get("repo_hint").and_then(|v| v.as_str());

        let members_val = match obj.get("members").and_then(|v| v.as_array()) {
            Some(arr) => arr,
            None => return ReceiveStatus::Malformed,
        };

        let mut members = Vec::new();
        let mut seen = HashSet::new();
        for m_val in members_val {
            let ep = match m_val.get("endpoint_id").and_then(|v| v.as_str()) {
                Some(e) if ProjectRef::is_endpoint_id(e) => e,
                _ => return ReceiveStatus::Malformed,
            };
            let dname = m_val
                .get("display_name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if seen.insert(ep.to_string()) {
                members.push(RosterMember::new(ep, dname));
                if members.len() >= MAX_MEMBERS {
                    break;
                }
            }
        }

        // Creator verification
        if sender != project.creator {
            return ReceiveStatus::NotCreator;
        }

        let mut map = match self.rosters.write() {
            Ok(m) => m,
            Err(_) => return ReceiveStatus::Malformed,
        };

        let key = project.key();
        if let Some(current) = map.get(&key)
            && version <= current.version
        {
            return ReceiveStatus::Stale;
        }

        let roster = AgentRoster {
            project_key: key.clone(),
            project_ref: project,
            version,
            title: title.to_string(),
            repo_hint: repo_hint.map(|h| h.to_string()),
            members,
        };

        map.insert(key, roster);
        ReceiveStatus::Stored
    }
}
