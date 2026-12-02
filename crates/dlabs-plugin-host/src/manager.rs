use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use axum::Json;
use axum::http::{self, StatusCode};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Standard API response message structure for plugin host responses.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiMessage {
    pub message: String,
    pub key: String,
    pub params: Value,
}

impl ApiMessage {
    pub fn new(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            message: message.into(),
            params: Value::Array(Vec::new()),
        }
    }
}
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use wasmtime::Store;
use wasmtime::component::Linker;
use wasmtime_wasi_http::p2::WasiHttpView;
use wasmtime_wasi_http::p2::bindings::ProxyPre;
use wasmtime_wasi_http::p2::bindings::http::types::{ErrorCode, Scheme};
use wasmtime_wasi_http::p2::body::HyperOutgoingBody;

use crate::cache::CompileCache;
use crate::capabilities::add_capabilities_to_linker;
use crate::capabilities::db::{init_db, run_migrations};
use crate::engine::HostEngine;
use crate::error::PluginHostError;
use crate::metrics::{PluginMetrics, PluginMetricsSnapshot};
use crate::package::{PackageInstancePre, PackageLimits};
use crate::permissions::PackagePermissions;
use crate::state::{PluginCtx, PluginHostServices};

/// An MCP tool exported by a package; `input_schema` is its JSON Schema as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestMcpTool {
    pub name: String,
    pub description: String,
    pub input_schema: String,
    pub read_only: bool,
    pub allowed_with_peer_data: bool,
}

/// Central manager orchestrating plugin package compilation, caching, pre-instantiation, and HTTP dispatch.
pub struct PluginHostManager {
    engine: Arc<HostEngine>,
    cache: Arc<CompileCache>,
    packages: RwLock<HashMap<String, Arc<PackageInstancePre>>>,
    services: Arc<PluginHostServices>,
    pub(crate) doc_topics: Arc<crate::capabilities::p2p::DocTopicStore>,
}

impl std::fmt::Debug for PluginHostManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginHostManager")
            .field("cache", &self.cache)
            .field("services", &self.services)
            .finish_non_exhaustive()
    }
}

impl PluginHostManager {
    /// Create a new plugin host manager with default host services.
    pub fn new(engine: Arc<HostEngine>, cache: Arc<CompileCache>) -> Self {
        Self::with_services(engine, cache, Arc::new(PluginHostServices::default()))
    }

    /// Create a new plugin host manager with custom host services.
    pub fn with_services(
        engine: Arc<HostEngine>,
        cache: Arc<CompileCache>,
        services: Arc<PluginHostServices>,
    ) -> Self {
        Self {
            engine,
            cache,
            packages: RwLock::new(HashMap::new()),
            services,
            doc_topics: Arc::default(),
        }
    }

    /// Attaches the core SQLite pool so joined P2P doc topics persist across restarts.
    pub async fn set_core_db(&self, pool: sqlx::SqlitePool) -> Result<(), String> {
        self.doc_topics.attach_db(pool).await
    }

    /// Drops every P2P doc-topic ownership row belonging to `slug` (for package uninstall).
    pub async fn drop_doc_topics(&self, slug: &str) -> Result<(), String> {
        self.doc_topics.drop_slug(slug).await
    }

    /// Reference to shared host services.
    pub fn services(&self) -> &Arc<PluginHostServices> {
        &self.services
    }

    /// Register this manager as the cross-package dispatcher on host services.
    pub async fn register_dispatcher(self: &Arc<Self>) {
        self.services.set_package_caller(self.clone()).await;
    }

    /// Load and pre-instantiate a WebAssembly package component with default permissions.
    pub async fn load_package(
        &self,
        slug: &str,
        version: &str,
        wasm_bytes: &[u8],
        limits: Option<PackageLimits>,
    ) -> Result<Arc<PackageInstancePre>, PluginHostError> {
        self.load_package_with_options(slug, version, wasm_bytes, limits, None, None)
            .await
    }

    /// Load and pre-instantiate a package component with explicit permissions and migrations.
    pub async fn load_package_with_options(
        &self,
        slug: &str,
        version: &str,
        wasm_bytes: &[u8],
        limits: Option<PackageLimits>,
        permissions: Option<PackagePermissions>,
        migrations_dir: Option<&Path>,
    ) -> Result<Arc<PackageInstancePre>, PluginHostError> {
        let limits = limits.unwrap_or_default();
        let permissions = Arc::new(permissions.unwrap_or_default());

        // Setup package directory and SQLite database
        let pkg_dir = self.services.base_packages_dir.join(slug);
        let _ = tokio::fs::create_dir_all(&pkg_dir).await;
        let db_path = pkg_dir.join("data.sqlite");

        let db_pool = match dlabs_db::DbPool::connect(&db_path).await {
            Ok(pool) => {
                let sqlite_pool = pool.inner().clone();
                if let Err(e) = init_db(&sqlite_pool).await {
                    warn!(slug = %slug, error = %e, "Failed to initialize package db tables");
                }
                if let Some(mdir) = migrations_dir
                    && let Err(e) = run_migrations(&sqlite_pool, mdir).await
                {
                    warn!(slug = %slug, error = %e, "Failed running migrations");
                }
                Some(sqlite_pool)
            }
            Err(e) => {
                warn!(slug = %slug, error = %e, "Failed connecting to package database");
                None
            }
        };

        let component = self
            .cache
            .get_or_compile(self.engine.engine(), slug, wasm_bytes)?;

        let mut linker = Linker::<PluginCtx>::new(self.engine.engine());
        wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
        wasmtime_wasi_http::p2::add_only_http_to_linker_async(&mut linker)?;
        add_capabilities_to_linker(&mut linker)
            .map_err(|e| PluginHostError::Engine(format!("Failed to link capabilities: {e}")))?;

        let instance_pre = linker
            .instantiate_pre(&component)
            .map_err(|e| PluginHostError::Instantiation(slug.to_string(), e.to_string()))?;

        let pre = ProxyPre::new(instance_pre.clone())
            .map_err(|e| PluginHostError::Instantiation(slug.to_string(), e.to_string()))?;

        let package_pre = crate::package::PackagePre::new(instance_pre)
            .map_err(|e| PluginHostError::Instantiation(slug.to_string(), e.to_string()))?;

        let package = Arc::new(PackageInstancePre {
            slug: slug.to_string(),
            version: version.to_string(),
            limits,
            permissions,
            metrics: Arc::new(PluginMetrics::new()),
            component,
            pre,
            package_pre,
            db_pool,
        });

        self.packages
            .write()
            .await
            .insert(slug.to_string(), package.clone());

        info!(slug = %slug, version = %version, "Successfully loaded plugin package");

        Ok(package)
    }

    /// Unload an active package.
    pub async fn unload_package(&self, slug: &str) -> bool {
        let removed = self.packages.write().await.remove(slug).is_some();
        if removed {
            info!(slug = %slug, "Unloaded plugin package");
        }
        removed
    }

    /// Instantiates a package guest in a fresh store whose epoch deadline is `deadline_ticks` (100 ms each).
    async fn instantiate_guest(
        &self,
        slug: &str,
        deadline_ticks: impl FnOnce(&PackageInstancePre) -> u64,
    ) -> Result<(Store<PluginCtx>, crate::package::Package), String> {
        let package = self
            .get_package(slug)
            .await
            .ok_or_else(|| format!("package-not-found: {slug}"))?;

        let mut store = Store::new(
            self.engine.engine(),
            PluginCtx::with_capabilities(
                package.slug.clone(),
                package.version.clone(),
                package.permissions.clone(),
                package.db_pool.clone(),
                self.services.clone(),
            )
            .with_doc_topics(self.doc_topics.clone()),
        );
        store.set_epoch_deadline(deadline_ticks(&package));

        let guest_pkg = package
            .package_pre
            .instantiate_async(&mut store)
            .await
            .map_err(|e| format!("instantiation-failed: {e}"))?;
        Ok((store, guest_pkg))
    }

    /// Dispatch an extension call to a package's exported extensions interface.
    pub async fn dispatch_extension(
        &self,
        slug: &str,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String> {
        let (mut store, guest_pkg) = self
            .instantiate_guest(slug, |p| p.limits.http_epoch_deadline_ticks())
            .await?;
        guest_pkg
            .dlabsos_plugin_extensions()
            .call_call(&mut store, point, method, input_json)
            .await
            .map_err(|e| format!("execution-failed: {e}"))?
    }

    /// Deliver a named event to a package's exported `events` interface.
    pub async fn dispatch_event(&self, slug: &str, name: &str, payload_json: &str) -> Result<(), String> {
        let (mut store, guest_pkg) = self
            .instantiate_guest(slug, |p| p.limits.http_epoch_deadline_ticks())
            .await?;
        guest_pkg
            .dlabsos_plugin_events()
            .call_on_event(&mut store, name, payload_json)
            .await
            .map_err(|e| format!("execution-failed: {e}"))?
    }

    /// Run a queued job through a package's exported `jobs.run-job`, bounded by `PACKAGE_JOB_TIMEOUT_SECS`.
    pub async fn dispatch_job(&self, slug: &str, name: &str, payload_json: &str) -> Result<String, String> {
        let (mut store, guest_pkg) = self
            .instantiate_guest(slug, |_| crate::dispatch::PACKAGE_JOB_TIMEOUT_SECS.saturating_mul(10))
            .await?;
        guest_pkg
            .dlabsos_plugin_jobs()
            .call_run_job(&mut store, name, payload_json)
            .await
            .map_err(|e| format!("execution-failed: {e}"))?
    }

    /// MCP tools a package exports through its `mcp` interface.
    pub async fn list_mcp_tools(&self, slug: &str) -> Result<Vec<GuestMcpTool>, String> {
        let (mut store, guest_pkg) = self
            .instantiate_guest(slug, |p| p.limits.http_epoch_deadline_ticks())
            .await?;
        let tools = guest_pkg
            .dlabsos_plugin_mcp()
            .call_list_tools(&mut store)
            .await
            .map_err(|e| format!("execution-failed: {e}"))?;
        Ok(tools
            .into_iter()
            .map(|t| GuestMcpTool {
                name: t.name,
                description: t.description,
                input_schema: t.input_schema,
                read_only: t.read_only,
                allowed_with_peer_data: t.allowed_with_peer_data,
            })
            .collect())
    }

    /// Runs one MCP tool of a package; returns its content and whether it is an error result.
    pub async fn call_mcp_tool(&self, slug: &str, name: &str, args_json: &str) -> Result<(String, bool), String> {
        let (mut store, guest_pkg) = self
            .instantiate_guest(slug, |p| p.limits.http_epoch_deadline_ticks())
            .await?;
        let result = guest_pkg
            .dlabsos_plugin_mcp()
            .call_call_tool(&mut store, name, args_json)
            .await
            .map_err(|e| format!("execution-failed: {e}"))?;
        Ok((result.content, result.is_error))
    }

    /// Snapshot of every loaded package.
    pub async fn loaded_packages(&self) -> Vec<Arc<PackageInstancePre>> {
        self.packages.read().await.values().cloned().collect()
    }

    /// Retrieve pre-instantiated package by slug.
    pub async fn get_package(&self, slug: &str) -> Option<Arc<PackageInstancePre>> {
        self.packages.read().await.get(slug).cloned()
    }

    /// Retrieve runtime metrics snapshot for a loaded package.
    pub async fn get_metrics(&self, slug: &str) -> Option<PluginMetricsSnapshot> {
        let packages = self.packages.read().await;
        packages.get(slug).map(|p| p.metrics.snapshot())
    }

    /// Dispatch incoming HTTP request to a package's wasi:http/incoming-handler.
    pub async fn dispatch_http(&self, slug: &str, req: axum::extract::Request) -> Response {
        let package = match self.get_package(slug).await {
            Some(pkg) => pkg,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(ApiMessage::new(
                        "plugin.not_found",
                        format!("Plugin '{slug}' not found or not active"),
                    )),
                )
                    .into_response();
            }
        };

        let start_time = Instant::now();
        package.metrics.record_start();

        let ctx = PluginCtx::with_capabilities(
            package.slug.clone(),
            package.version.clone(),
            package.permissions.clone(),
            package.db_pool.clone(),
            self.services.clone(),
        )
        .with_doc_topics(self.doc_topics.clone());

        let mut store = Store::new(self.engine.engine(), ctx);

        // Enforce epoch-based timeout deadline
        store.set_epoch_deadline(package.limits.http_epoch_deadline_ticks());

        let (mut parts, body) = req.into_parts();

        // Ensure authority / Host header is populated for WASI HTTP
        if !parts.headers.contains_key(http::header::HOST) {
            parts.headers.insert(
                http::header::HOST,
                http::HeaderValue::from_static("localhost"),
            );
        }

        // Strip leading /api/plugins/{slug}, /api/widgets/{slug}, /api/{slug}, or /{slug} prefix so guest router sees relative paths
        let raw_path = parts.uri.path();
        let api_prefix = format!("/api/plugins/{slug}");
        let widget_api_prefix = format!("/api/widgets/{slug}");
        let direct_api_prefix = format!("/api/{slug}");
        let slug_prefix = format!("/{slug}");
        let stripped = if let Some(p) = raw_path.strip_prefix(&api_prefix) {
            p
        } else if let Some(p) = raw_path.strip_prefix(&widget_api_prefix) {
            p
        } else if let Some(p) = raw_path.strip_prefix(&direct_api_prefix) {
            p
        } else if let Some(p) = raw_path.strip_prefix(&slug_prefix) {
            p
        } else {
            raw_path
        };
        let final_path = if stripped.is_empty() { "/" } else { stripped };
        let new_uri_str = if let Some(q) = parts.uri.query() {
            format!("{final_path}?{q}")
        } else {
            final_path.to_string()
        };
        if let Ok(new_uri) = new_uri_str.parse::<http::Uri>() {
            parts.uri = new_uri;
        }

        let mapped_body = body.map_err(|e| ErrorCode::InternalError(Some(e.to_string())));

        let hyper_req = hyper::Request::from_parts(parts, mapped_body);

        let incoming_req = match store
            .data_mut()
            .http()
            .new_incoming_request(Scheme::Http, hyper_req)
        {
            Ok(r) => r,
            Err(e) => {
                package.metrics.record_failure(start_time.elapsed());
                let err_str = e.to_string();
                error!(slug = %slug, error = %err_str, "Failed to create WASI incoming request");
                return (
                    StatusCode::BAD_REQUEST,
                    Json(ApiMessage::new("plugin.invalid_request", err_str)),
                )
                    .into_response();
            }
        };

        let (sender, receiver) = tokio::sync::oneshot::channel::<
            Result<hyper::Response<HyperOutgoingBody>, ErrorCode>,
        >();

        let outparam = match store.data_mut().http().new_response_outparam(sender) {
            Ok(o) => o,
            Err(e) => {
                package.metrics.record_failure(start_time.elapsed());
                let err_str = e.to_string();
                error!(slug = %slug, error = %err_str, "Failed to create WASI response outparam");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiMessage::new("plugin.host_error", err_str)),
                )
                    .into_response();
            }
        };

        let pre = package.pre.clone();
        let task = tokio::task::spawn(async move {
            let proxy = pre.instantiate_async(&mut store).await?;
            proxy
                .wasi_http_incoming_handler()
                .call_handle(&mut store, incoming_req, outparam)
                .await
        });

        // Enforce host-level timeout guard
        let guard_timeout =
            std::time::Duration::from_secs(package.limits.http_timeout_s.saturating_add(2));

        let receiver_result = match tokio::time::timeout(guard_timeout, receiver).await {
            Ok(res) => res,
            Err(_) => {
                package.metrics.record_timeout();
                package.metrics.record_failure(start_time.elapsed());
                warn!(slug = %slug, elapsed = ?start_time.elapsed(), "Plugin guest request timed out on host deadline");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiMessage::new(
                        "plugin.guest_failed",
                        "Guest plugin execution failed",
                    )),
                )
                    .into_response();
            }
        };

        match receiver_result {
            Ok(Ok(hyper_resp)) => {
                let metrics = package.metrics.clone();
                tokio::task::spawn(async move {
                    let _ = task.await;
                    metrics.record_success(start_time.elapsed());
                });

                let (resp_parts, resp_body) = hyper_resp.into_parts();
                let axum_body = axum::body::Body::new(resp_body);
                Response::from_parts(resp_parts, axum_body)
            }
            Ok(Err(error_code)) => {
                package.metrics.record_failure(start_time.elapsed());
                error!(slug = %slug, ?error_code, "Guest returned WASI HTTP error code");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiMessage::new(
                        "plugin.guest_failed",
                        "Guest plugin execution failed",
                    )),
                )
                    .into_response()
            }
            Err(_) => {
                // Outparam sender dropped: guest trapped, panicked, or exceeded epoch deadline
                package.metrics.record_failure(start_time.elapsed());
                match task.await {
                    Ok(Err(err)) => {
                        let is_timeout = if let Some(trap) = err.downcast_ref::<wasmtime::Trap>() {
                            *trap == wasmtime::Trap::Interrupt
                        } else {
                            let s = err.to_string();
                            s.contains("interrupt") || s.contains("epoch")
                        };

                        if is_timeout {
                            package.metrics.record_timeout();
                            warn!(slug = %slug, elapsed = ?start_time.elapsed(), "Plugin guest exceeded execution deadline");
                        } else {
                            package.metrics.record_trap();
                            warn!(slug = %slug, error = %err, "Plugin guest trapped");
                        }
                    }
                    Err(join_err) => {
                        package.metrics.record_trap();
                        warn!(slug = %slug, error = %join_err, "Plugin guest task panicked");
                    }
                    Ok(Ok(())) => {
                        package.metrics.record_trap();
                        debug!(slug = %slug, "Plugin guest exited without setting response");
                    }
                }

                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiMessage::new(
                        "plugin.guest_failed",
                        "Guest plugin execution failed",
                    )),
                )
                    .into_response()
            }
        }
    }
}

#[async_trait::async_trait]
impl crate::capabilities::packages::PackageCaller for PluginHostManager {
    async fn call_package(
        &self,
        target_package: &str,
        point: &str,
        method: &str,
        input_json: &str,
    ) -> Result<String, String> {
        self.dispatch_extension(target_package, point, method, input_json)
            .await
    }
}
