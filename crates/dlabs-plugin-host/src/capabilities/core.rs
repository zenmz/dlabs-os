use std::collections::HashMap;

use crate::capabilities::bindings::dlabsos::plugin::core::{ProjectInfo, TaskInfo};

/// In-memory storage for core projects and workspace tasks.
#[derive(Debug, Clone, Default)]
pub struct CoreStore {
    pub projects: Vec<ProjectInfo>,
    pub tasks: HashMap<String, TaskInfo>,
}

impl CoreStore {
    /// Create a new CoreStore initialized with optional demo data.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a project to the store.
    pub fn add_project(
        &mut self,
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl Into<String>,
    ) {
        let created_at = chrono::Utc::now().to_rfc3339();
        self.projects.push(ProjectInfo {
            id: id.into(),
            name: name.into(),
            path: path.into(),
            created_at,
        });
    }

    /// Add a task to the store.
    pub fn add_task(
        &mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        status: impl Into<String>,
        project_id: Option<String>,
    ) {
        let id = id.into();
        self.tasks.insert(
            id.clone(),
            TaskInfo {
                id,
                title: title.into(),
                status: status.into(),
                project_id,
            },
        );
    }

    /// Retrieve all projects.
    pub fn get_projects(&self) -> Vec<ProjectInfo> {
        self.projects.clone()
    }

    /// Retrieve task by id.
    pub fn get_task(&self, task_id: &str) -> Option<TaskInfo> {
        self.tasks.get(task_id).cloned()
    }

    /// Update task status.
    pub fn update_task(&mut self, task_id: &str, status: &str) -> Result<(), String> {
        if let Some(task) = self.tasks.get_mut(task_id) {
            task.status = status.to_string();
            Ok(())
        } else {
            Err(format!("task-not-found: {task_id}"))
        }
    }
}
