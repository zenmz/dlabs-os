use async_trait::async_trait;

pub use crate::capabilities::bindings::dlabsos::plugin::core::{ProjectInfo, TaskInfo};

/// Host side of the `core` hostcalls: shared projects and core workspace tasks.
#[async_trait]
pub trait CoreProvider: Send + Sync {
    async fn get_projects(&self) -> Vec<ProjectInfo>;

    async fn get_task(&self, task_id: &str) -> Option<TaskInfo>;

    async fn update_task(&self, task_id: &str, status: &str) -> Result<(), String>;
}
