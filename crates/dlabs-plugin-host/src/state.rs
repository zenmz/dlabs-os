use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;
use wasmtime::component::ResourceTable;
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};
use wasmtime_wasi_http::WasiHttpCtx;
use wasmtime_wasi_http::p2::{WasiHttpCtxView, WasiHttpView};

use crate::permissions::PackagePermissions;

/// Host-provided shared services available across plugin invocations.
pub struct PluginHostServices {
    pub settings: Arc<RwLock<HashMap<String, String>>>,
    pub encrypter: Option<Arc<dlabs_crypt::Encrypter>>,
    pub i18n: Arc<dlabs_i18n::I18n>,
    pub base_packages_dir: PathBuf,
    pub projects_dir: Option<PathBuf>,
    pub home_dir: Option<PathBuf>,
    pub workspace_dir: Option<PathBuf>,
    pub http_client: reqwest::Client,
    pub event_bus: Arc<dlabs_events::EventBus>,
    pub broadcaster: Option<Arc<dlabs_realtime::Broadcaster>>,
    pub job_queue: Option<Arc<dlabs_jobs::JobQueue>>,
    pub p2p: Option<Arc<dlabs_p2p::P2pHandle>>,
    pub license_resolver: Arc<RwLock<Option<Arc<dyn crate::capabilities::licensing::LicenseResolver>>>>,
    /// Backs the `core` hostcalls; unset until the host wires its database and agent mesh.
    pub core_provider: Arc<RwLock<Option<Arc<dyn crate::capabilities::core::CoreProvider>>>>,
    /// Backs the `notify` hostcalls with the core notification store.
    pub notify_sink: Arc<RwLock<Option<Arc<dyn crate::capabilities::notify::NotifySink>>>>,
    /// Loopback base URL of the in-process agent runtime, for the `core.agent-base-url` hostcall.
    pub agent_base_url: Option<String>,
    pub package_caller: Arc<RwLock<Option<Arc<dyn crate::capabilities::packages::PackageCaller>>>>,
    /// Backs the `packages` list/pack/install hostcalls; unset until the host wires its installer.
    pub package_admin: Arc<RwLock<Option<Arc<dyn crate::capabilities::packages::PackageAdmin>>>>,
    /// Application storage root holding `licensing/keys/{role}.envelope.json` (`keyvault.unlock`); unset = no KeyVault.
    pub keyvault_storage: Option<PathBuf>,
}

impl PluginHostServices {
    /// Configure the license resolver backing the `licensing.get-status` hostcall.
    pub async fn set_license_resolver(
        &self,
        resolver: Arc<dyn crate::capabilities::licensing::LicenseResolver>,
    ) {
        *self.license_resolver.write().await = Some(resolver);
    }

    pub fn resolve_scope_root(&self, slug: &str, scope: &str) -> Result<PathBuf, String> {
        match scope {
            "data" => {
                let path = self.base_packages_dir.join(slug).join("files");
                std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                Ok(path)
            }
            "storage" => {
                let root = self
                    .base_packages_dir
                    .parent()
                    .unwrap_or(&self.base_packages_dir)
                    .join("storage");
                std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                Ok(root)
            }
            "projects" => self
                .projects_dir
                .clone()
                .ok_or_else(|| "projects directory not configured".to_string()),
            "home" => self
                .home_dir
                .clone()
                .ok_or_else(|| "home directory not configured".to_string()),
            "home.claude" => self
                .home_dir
                .clone()
                .map(|home| home.join(".claude"))
                .ok_or_else(|| "home directory not configured".to_string()),
            "workspace.claude" => self
                .workspace_dir
                .clone()
                .map(|workspace| workspace.join(".claude"))
                .ok_or_else(|| "workspace directory not configured".to_string()),
            other => Err(format!("permission-denied: files:{other}")),
        }
    }

    /// License status for a package; unresolvable lookups fail closed.
    pub async fn license_status(
        &self,
        package_slug: &str,
    ) -> crate::capabilities::bindings::dlabsos::plugin::licensing::LicenseStatus {
        let resolver = self.license_resolver.read().await.clone();
        let Some(resolver) = resolver else {
            return crate::capabilities::licensing::license_unavailable();
        };
        match resolver.package_decision(package_slug).await {
            Ok(decision) => crate::capabilities::licensing::license_status(decision.as_ref()),
            Err(error) => {
                tracing::warn!(package_slug, %error, "License lookup failed");
                crate::capabilities::licensing::license_unavailable()
            }
        }
    }

    /// The license resolver backing the license store hostcalls.
    pub(crate) async fn license_store(&self) -> Result<Arc<dyn crate::capabilities::licensing::LicenseResolver>, String> {
        self.license_resolver.read().await.clone().ok_or_else(|| "license-store-unavailable".to_string())
    }

    /// Configure the sink backing the `notify` hostcalls.
    pub async fn set_notify_sink(&self, sink: Arc<dyn crate::capabilities::notify::NotifySink>) {
        *self.notify_sink.write().await = Some(sink);
    }

    pub(crate) async fn notify_sink(&self) -> Result<Arc<dyn crate::capabilities::notify::NotifySink>, String> {
        self.notify_sink
            .read()
            .await
            .clone()
            .ok_or_else(|| "notifications-unavailable".to_string())
    }

    /// Configure the provider backing the `core` hostcalls.
    pub async fn set_core_provider(&self, provider: Arc<dyn crate::capabilities::core::CoreProvider>) {
        *self.core_provider.write().await = Some(provider);
    }

    pub(crate) async fn core_provider(&self) -> Option<Arc<dyn crate::capabilities::core::CoreProvider>> {
        self.core_provider.read().await.clone()
    }

    /// Configure package dispatcher for cross-package extension calls.
    pub async fn set_package_caller(
        &self,
        caller: Arc<dyn crate::capabilities::packages::PackageCaller>,
    ) {
        *self.package_caller.write().await = Some(caller);
    }

    /// Dispatch call to another installed package.
    pub async fn call_package(
        &self,
        target_package: &str,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String> {
        let caller_opt = self.package_caller.read().await.clone();
        if let Some(caller) = caller_opt {
            caller
                .call_package(target_package, point, method, input_json)
                .await
        } else {
            Err(format!(
                "package-caller-not-configured: cannot call {target_package}"
            ))
        }
    }

    /// Configure the installer backing the `packages` list/pack/install hostcalls.
    pub async fn set_package_admin(&self, admin: Arc<dyn crate::capabilities::packages::PackageAdmin>) {
        *self.package_admin.write().await = Some(admin);
    }

    pub(crate) async fn package_admin(&self) -> Result<Arc<dyn crate::capabilities::packages::PackageAdmin>, String> {
        self.package_admin.read().await.clone().ok_or_else(|| "package-admin-unavailable".to_string())
    }
}

impl std::fmt::Debug for PluginHostServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginHostServices")
            .field("base_packages_dir", &self.base_packages_dir)
            .field("projects_dir", &self.projects_dir)
            .field("home_dir", &self.home_dir)
            .field("workspace_dir", &self.workspace_dir)
            .finish_non_exhaustive()
    }
}

impl Default for PluginHostServices {
    fn default() -> Self {
        let temp_dir = std::env::temp_dir().join("dlabs_plugins_default");
        let _ = std::fs::create_dir_all(&temp_dir);

        let broadcaster = Arc::new(dlabs_realtime::Broadcaster::new(
            dlabs_realtime::RealtimeState::new(dlabs_realtime::RealtimeConfig::default()),
        ));

        Self {
            settings: Arc::new(RwLock::new(HashMap::new())),
            encrypter: None,
            i18n: Arc::new(dlabs_i18n::I18n::default()),
            base_packages_dir: temp_dir,
            projects_dir: None,
                home_dir: None,
            workspace_dir: None,
            http_client: reqwest::Client::new(),
            event_bus: Arc::new(dlabs_events::EventBus::default()),
            broadcaster: Some(broadcaster),
            job_queue: None,
            p2p: None,
            license_resolver: Arc::new(RwLock::new(None)),
            core_provider: Arc::new(RwLock::new(None)),
            notify_sink: Arc::new(RwLock::new(None)),
            agent_base_url: None,
            package_caller: Arc::new(RwLock::new(None)),
            package_admin: Arc::new(RwLock::new(None)),
            keyvault_storage: None,
        }
    }
}

/// Context state stored in the Wasmtime Store for each plugin call.
pub struct PluginCtx {
    pub slug: String,
    pub version: String,
    pub wasi: WasiCtx,
    pub http: WasiHttpCtx,
    pub table: ResourceTable,
    pub permissions: Arc<PackagePermissions>,
    pub db_pool: Option<sqlx::SqlitePool>,
    pub services: Arc<PluginHostServices>,
    pub(crate) doc_topics: Arc<crate::capabilities::p2p::DocTopicStore>,
}

impl PluginCtx {
    /// Root for a file scope, with everything it needs owned so the returned future is `Send` (`WasiCtx` is not
    /// `Sync`, and a file hostcall must stay `Send`).
    /// `project:<id>` is resolved against this package's own `projects` registry, so the id is one it registered
    /// itself; every other scope comes from the host's fixed list.
    pub async fn scope_root(
        slug: String,
        services: Arc<PluginHostServices>,
        db_pool: Option<sqlx::SqlitePool>,
        scope: String,
    ) -> Result<PathBuf, String> {
        let Some(raw) = scope.strip_prefix("project:") else {
            return services.resolve_scope_root(&slug, &scope);
        };
        let id: i64 = raw.parse().map_err(|_| format!("permission-denied: files:{scope}"))?;
        let pool = db_pool.ok_or_else(|| "package database not configured".to_string())?;
        let path: Option<String> = sqlx::query_scalar("SELECT path FROM projects WHERE id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await
            .map_err(|e| e.to_string())?
            .flatten();
        let path = path
            .filter(|p| !p.trim().is_empty())
            .ok_or_else(|| format!("unknown project: {id}"))?;
        let root = PathBuf::from(path);
        // A project whose folder moved away stays closed instead of handing back a root that no longer exists.
        if !root.is_dir() {
            return Err(format!("unknown project: {id}"));
        }
        Ok(root)
    }
}

impl std::fmt::Debug for PluginCtx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginCtx")
            .field("slug", &self.slug)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

impl PluginCtx {
    /// Create a new store context with default services and deny-by-default permissions.
    pub fn new(slug: impl Into<String>, version: impl Into<String>) -> Self {
        Self::with_capabilities(
            slug,
            version,
            Arc::new(PackagePermissions::default()),
            None,
            Arc::new(PluginHostServices::default()),
        )
    }

    /// Create a new store context with custom capabilities, database pool, and permissions.
    pub fn with_capabilities(
        slug: impl Into<String>,
        version: impl Into<String>,
        permissions: Arc<PackagePermissions>,
        db_pool: Option<sqlx::SqlitePool>,
        services: Arc<PluginHostServices>,
    ) -> Self {
        let mut wasi_builder = WasiCtxBuilder::new();
        wasi_builder.inherit_stdout().inherit_stderr();
        if let Ok(adapter) = std::panic::catch_unwind(dlabs_keyvault::MachineIdResolver::detect)
            && let Ok(id) = adapter.current()
        {
            wasi_builder.env("DLABS_MACHINE_ID", &id);
            wasi_builder.env("DLABS_PLATFORM_NS", adapter.platform_namespace());
        }
        let wasi = wasi_builder.build();

        Self {
            slug: slug.into(),
            version: version.into(),
            wasi,
            http: WasiHttpCtx::new(),
            table: ResourceTable::new(),
            permissions,
            db_pool,
            services,
            doc_topics: Arc::default(),
        }
    }

    pub(crate) fn with_doc_topics(
        mut self,
        doc_topics: Arc<crate::capabilities::p2p::DocTopicStore>,
    ) -> Self {
        self.doc_topics = doc_topics;
        self
    }

}

#[cfg(test)]
mod tests {
    use super::{PackagePermissions, PluginCtx, PluginHostServices};

    #[test]
    fn default_context_denies_db_http_and_process() {
        let ctx = PluginCtx::new("test-plugin", "1.0.0");

        assert!(!ctx.permissions.db);
        assert!(ctx.permissions.http.is_empty());
        assert!(ctx.permissions.process.is_empty());
    }

    #[test]
    fn default_host_services_have_no_encrypter_or_license_resolver() {
        let services = PluginHostServices::default();

        assert!(services.encrypter.is_none());
        assert!(services.license_resolver.try_read().is_ok_and(|resolver| resolver.is_none()));
    }

    #[test]
    fn default_permissions_deny_db_http_and_process() {
        let permissions = PackagePermissions::default();

        assert!(!permissions.db);
        assert!(permissions.http.is_empty());
        assert!(permissions.process.is_empty());
    }
}

impl WasiView for PluginCtx {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl WasiHttpView for PluginCtx {
    fn http(&mut self) -> WasiHttpCtxView<'_> {
        WasiHttpCtxView {
            ctx: &mut self.http,
            table: &mut self.table,
            hooks: Default::default(),
        }
    }
}
