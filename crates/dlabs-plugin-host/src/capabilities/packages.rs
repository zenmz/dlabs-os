use async_trait::async_trait;

/// Interface for dispatching cross-package extension calls.
#[async_trait]
pub trait PackageCaller: Send + Sync {
    async fn call_package(
        &self,
        target_package: &str,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String>;
}
