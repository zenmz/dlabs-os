use async_trait::async_trait;

pub use crate::capabilities::bindings::dlabsos::plugin::core::{ProjectInfo, TaskInfo};

/// Host side of the `core` hostcalls: shared projects and core workspace tasks.
#[async_trait]
pub trait CoreProvider: Send + Sync {
    async fn get_projects(&self) -> Vec<ProjectInfo>;

    async fn get_task(&self, task_id: &str) -> Option<TaskInfo>;

    async fn update_task(&self, task_id: &str, status: &str) -> Result<(), String>;

    /// `(platform namespace, machine id)` from the KeyVault resolver, so a guest can bind an envelope to this machine.
    async fn machine_id(&self) -> Result<(String, String), String>;

    /// Loopback base URL of the agent runtime, e.g. `http://127.0.0.1:3037`.
    fn agent_base_url(&self) -> String;

    /// The machine-wide AI switch; false when it cannot be read.
    fn ai_enabled(&self) -> bool;
}
