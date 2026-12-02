use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const POINT_CODE_WORKBENCH: &str = "code-workbench";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenRepoRequest {
    pub repo_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenRepoResponse {
    pub project_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TaskChanges {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    #[serde(default)]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PushTaskRequest {
    pub repo_path: String,
    pub title: String,
    pub description: Option<String>,
    pub external_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PushTaskResponse {
    pub id: i64,
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncTaskRequest {
    pub external_ref: String,
    pub changes: TaskChanges,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncTaskResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetachTaskRequest {
    pub external_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetachTaskResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkDependenciesRequest {
    pub external_ref: String,
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkDependenciesResponse {
    pub ok: bool,
}

/// Client helper for invoking the `code-workbench` extension point on DCode.
#[derive(Debug, Clone, Copy)]
pub struct CodeWorkbenchClient;

impl CodeWorkbenchClient {
    pub fn open_repo(target_pkg: &str, repo_path: &str) -> Result<OpenRepoResponse, String> {
        let req = OpenRepoRequest {
            repo_path: repo_path.to_string(),
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_CODE_WORKBENCH, "open_repo", &req)
    }

    pub fn push_task(
        target_pkg: &str,
        repo_path: &str,
        title: &str,
        description: Option<&str>,
        external_ref: &str,
    ) -> Result<PushTaskResponse, String> {
        let req = PushTaskRequest {
            repo_path: repo_path.to_string(),
            title: title.to_string(),
            description: description.map(|s| s.to_string()),
            external_ref: external_ref.to_string(),
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_CODE_WORKBENCH, "push_task", &req)
    }

    pub fn sync_task(
        target_pkg: &str,
        external_ref: &str,
        changes: TaskChanges,
    ) -> Result<SyncTaskResponse, String> {
        let req = SyncTaskRequest {
            external_ref: external_ref.to_string(),
            changes,
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_CODE_WORKBENCH, "sync_task", &req)
    }

    pub fn detach_task(target_pkg: &str, external_ref: &str) -> Result<DetachTaskResponse, String> {
        let req = DetachTaskRequest {
            external_ref: external_ref.to_string(),
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_CODE_WORKBENCH, "detach_task", &req)
    }

    pub fn link_dependencies(
        target_pkg: &str,
        external_ref: &str,
        add: Vec<String>,
        remove: Vec<String>,
    ) -> Result<LinkDependenciesResponse, String> {
        let req = LinkDependenciesRequest {
            external_ref: external_ref.to_string(),
            add,
            remove,
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_CODE_WORKBENCH, "link_dependencies", &req)
    }
}
