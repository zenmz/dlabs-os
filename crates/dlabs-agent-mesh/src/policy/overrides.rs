use crate::project_ref::ProjectRef;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

/// Contact overrides: deny per contact matching `App\AgentMesh\Policy\ContactOverrides`.
#[derive(Debug, Default)]
pub struct ContactOverrides {
    blocked: RwLock<HashSet<String>>,
}

impl ContactOverrides {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn deny(&self, endpoint_id: &str) {
        if let Ok(mut set) = self.blocked.write() {
            set.insert(endpoint_id.to_string());
        }
    }

    pub fn clear(&self, endpoint_id: &str) {
        if let Ok(mut set) = self.blocked.write() {
            set.remove(endpoint_id);
        }
    }

    pub fn is_blocked(&self, endpoint_id: &str) -> bool {
        self.blocked
            .read()
            .map(|set| set.contains(endpoint_id))
            .unwrap_or(false)
    }

    pub fn blocked(&self) -> Vec<String> {
        self.blocked
            .read()
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// Private projects matching `App\AgentMesh\Policy\PrivateProjects`.
#[derive(Debug, Default)]
pub struct PrivateProjects {
    private: RwLock<HashSet<String>>,
}

impl PrivateProjects {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, project: &ProjectRef, is_private: bool) {
        if let Ok(mut set) = self.private.write() {
            let key = project.key();
            if is_private {
                set.insert(key);
            } else {
                set.remove(&key);
            }
        }
    }

    pub fn is_private(&self, project: &ProjectRef) -> bool {
        self.private
            .read()
            .map(|set| set.contains(&project.key()))
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoBindingItem {
    pub project_ref: ProjectRef,
    pub path: String,
    pub repo_hint: Option<String>,
}

/// Repo bindings matching `App\AgentMesh\Policy\RepoBindings`.
#[derive(Debug, Default)]
pub struct RepoBindings {
    bindings: RwLock<HashMap<String, RepoBindingItem>>,
}

impl RepoBindings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn confirm(&self, project: &ProjectRef, path: &str) {
        if let Ok(mut map) = self.bindings.write() {
            map.insert(
                project.key(),
                RepoBindingItem {
                    project_ref: project.clone(),
                    path: path.to_string(),
                    repo_hint: None,
                },
            );
        }
    }

    pub fn unbind(&self, project: &ProjectRef) {
        if let Ok(mut map) = self.bindings.write() {
            map.remove(&project.key());
        }
    }

    pub fn bound(&self, project: &ProjectRef) -> Option<String> {
        self.bindings
            .read()
            .ok()?
            .get(&project.key())
            .map(|item| item.path.clone())
    }

    pub fn overview(&self) -> Vec<RepoBindingItem> {
        self.bindings
            .read()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default()
    }
}
