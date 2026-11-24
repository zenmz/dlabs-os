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
    pub http_client: reqwest::Client,
    pub event_bus: Arc<dlabs_events::EventBus>,
    pub broadcaster: Option<Arc<dlabs_realtime::Broadcaster>>,
    pub job_queue: Option<Arc<dlabs_jobs::JobQueue>>,
}

impl std::fmt::Debug for PluginHostServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginHostServices")
            .field("base_packages_dir", &self.base_packages_dir)
            .field("projects_dir", &self.projects_dir)
            .field("home_dir", &self.home_dir)
            .finish_non_exhaustive()
    }
}

impl Default for PluginHostServices {
    fn default() -> Self {
        let temp_dir = std::env::temp_dir().join("dlabs_plugins_default");
        let _ = std::fs::create_dir_all(&temp_dir);

        let key = dlabs_crypt::Key::from_bytes([0x42; 32]);
        let encrypter = Arc::new(dlabs_crypt::Encrypter::new(key, Vec::new()));

        let broadcaster = Arc::new(dlabs_realtime::Broadcaster::new(
            dlabs_realtime::RealtimeState::new(dlabs_realtime::RealtimeConfig::default()),
        ));

        Self {
            settings: Arc::new(RwLock::new(HashMap::new())),
            encrypter: Some(encrypter),
            i18n: Arc::new(dlabs_i18n::I18n::default()),
            base_packages_dir: temp_dir,
            projects_dir: None,
            home_dir: None,
            http_client: reqwest::Client::new(),
            event_bus: Arc::new(dlabs_events::EventBus::default()),
            broadcaster: Some(broadcaster),
            job_queue: None,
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
    /// Create a new store context with default services and allow_all permissions.
    pub fn new(slug: impl Into<String>, version: impl Into<String>) -> Self {
        Self::with_capabilities(
            slug,
            version,
            Arc::new(PackagePermissions::allow_all()),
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
        let wasi = WasiCtxBuilder::new()
            .inherit_stdout()
            .inherit_stderr()
            .build();

        Self {
            slug: slug.into(),
            version: version.into(),
            wasi,
            http: WasiHttpCtx::new(),
            table: ResourceTable::new(),
            permissions,
            db_pool,
            services,
        }
    }

    /// Resolve root directory path for a filesystem scope.
    pub fn resolve_scope_root(&self, scope: &str) -> Result<PathBuf, String> {
        match scope {
            "data" => {
                let path = self
                    .services
                    .base_packages_dir
                    .join(&self.slug)
                    .join("files");
                std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
                Ok(path)
            }
            "projects" => self
                .services
                .projects_dir
                .clone()
                .ok_or_else(|| "projects directory not configured".to_string()),
            "home" => self
                .services
                .home_dir
                .clone()
                .ok_or_else(|| "home directory not configured".to_string()),
            other => Err(format!("permission-denied: files:{other}")),
        }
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
