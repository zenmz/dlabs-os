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

/// The node's package inventory and installer, as reached through the `packages` hostcalls.
#[async_trait]
pub trait PackageAdmin: Send + Sync {
    /// JSON array `[{kind, slug, name, version, protected, has_daemon, has_frontend}]`.
    async fn list_installed(&self) -> Result<serde_json::Value, String>;
    /// Archive bytes of an installed package, packed with the core packer.
    async fn pack(&self, kind: &str, slug: &str) -> Result<Vec<u8>, String>;
    /// Installs (force-upgrades) an archive of `kind` and loads its backend.
    async fn install(&self, kind: &str, archive: &[u8]) -> Result<serde_json::Value, String>;
    /// `{kernel_version, frontend_build, daemon_runner, os, platform}`.
    async fn node_capabilities(&self) -> serde_json::Value;
}
