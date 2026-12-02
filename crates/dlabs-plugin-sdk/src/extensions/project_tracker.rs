use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::code_workbench::TaskChanges;

pub const POINT_PROJECT_TRACKER: &str = "project-tracker";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackerProject {
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackerForRequest {
    pub repo_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackerForResponse {
    pub tracker: Option<TrackerProject>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackerContainer {
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContainersForRequest {
    pub repo_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContainersForResponse {
    pub containers: Vec<TrackerContainer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertTaskRequest {
    pub repo_path: String,
    pub task_ref: Option<String>,
    pub container_ref: Option<String>,
    pub changes: TaskChanges,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertTaskResult {
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub created: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpsertTaskResponse {
    pub result: Option<UpsertTaskResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetachTrackerTaskRequest {
    pub task_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DetachTrackerTaskResponse {
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlantRow {
    pub key: String,
    #[serde(rename = "type")]
    pub row_type: String, // 'module' | 'task'
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlantWorkRequest {
    pub repo_path: String,
    pub origin_ref: String,
    pub rows: Vec<PlantRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlantWorkResult {
    pub created: bool,
    pub created_keys: Vec<String>,
    pub removed_keys: Vec<String>,
    pub refs: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlantWorkResponse {
    pub result: Option<PlantWorkResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkItem {
    #[serde(rename = "ref")]
    pub ref_id: String,
    pub name: Option<String>,
    pub status: Option<String>,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkForRequest {
    pub repo_path: String,
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkForResponse {
    pub work: Option<Vec<WorkItem>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackerLinkDependenciesRequest {
    pub repo_path: String,
    pub task_ref: String,
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrackerLinkDependenciesResponse {
    pub ok: Option<bool>,
}

/// Client helper for invoking the `project-tracker` extension point on DProject.
#[derive(Debug, Clone, Copy)]
pub struct ProjectTrackerClient;

impl ProjectTrackerClient {
    pub fn tracker_for(target_pkg: &str, repo_path: &str) -> Result<TrackerForResponse, String> {
        let req = TrackerForRequest {
            repo_path: repo_path.to_string(),
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "tracker_for", &req)
    }

    pub fn containers_for(target_pkg: &str, repo_path: &str) -> Result<ContainersForResponse, String> {
        let req = ContainersForRequest {
            repo_path: repo_path.to_string(),
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "containers_for", &req)
    }

    pub fn upsert_task(
        target_pkg: &str,
        repo_path: &str,
        task_ref: Option<&str>,
        container_ref: Option<&str>,
        changes: TaskChanges,
    ) -> Result<UpsertTaskResponse, String> {
        let req = UpsertTaskRequest {
            repo_path: repo_path.to_string(),
            task_ref: task_ref.map(|s| s.to_string()),
            container_ref: container_ref.map(|s| s.to_string()),
            changes,
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "upsert_task", &req)
    }

    pub fn detach_task(target_pkg: &str, task_ref: &str) -> Result<DetachTrackerTaskResponse, String> {
        let req = DetachTrackerTaskRequest {
            task_ref: task_ref.to_string(),
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "detach_task", &req)
    }

    pub fn plant_work(
        target_pkg: &str,
        repo_path: &str,
        origin_ref: &str,
        rows: Vec<PlantRow>,
    ) -> Result<PlantWorkResponse, String> {
        let req = PlantWorkRequest {
            repo_path: repo_path.to_string(),
            origin_ref: origin_ref.to_string(),
            rows,
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "plant_work", &req)
    }

    pub fn work_for(
        target_pkg: &str,
        repo_path: &str,
        refs: Vec<String>,
    ) -> Result<WorkForResponse, String> {
        let req = WorkForRequest {
            repo_path: repo_path.to_string(),
            refs,
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "work_for", &req)
    }

    pub fn link_dependencies(
        target_pkg: &str,
        repo_path: &str,
        task_ref: &str,
        add: Vec<String>,
        remove: Vec<String>,
    ) -> Result<TrackerLinkDependenciesResponse, String> {
        let req = TrackerLinkDependenciesRequest {
            repo_path: repo_path.to_string(),
            task_ref: task_ref.to_string(),
            add,
            remove,
        };
        crate::capabilities::packages::call_json(target_pkg, POINT_PROJECT_TRACKER, "link_dependencies", &req)
    }
}
