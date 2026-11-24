use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use axum::Json;
use axum::http::{self, StatusCode};
use axum::response::{IntoResponse, Response};
use dlabs_http::ApiMessage;
use http_body_util::BodyExt;
use tokio::sync::RwLock;
use tracing::{debug, error, info, warn};
use wasmtime::Store;
use wasmtime::component::Linker;
use wasmtime_wasi_http::p2::WasiHttpView;
use wasmtime_wasi_http::p2::bindings::ProxyPre;
use wasmtime_wasi_http::p2::bindings::http::types::{ErrorCode, Scheme};
use wasmtime_wasi_http::p2::body::HyperOutgoingBody;

use crate::cache::CompileCache;
use crate::engine::HostEngine;
use crate::error::PluginHostError;
use crate::metrics::{PluginMetrics, PluginMetricsSnapshot};
use crate::package::{PackageInstancePre, PackageLimits};
use crate::state::PluginCtx;

/// Central manager orchestrating plugin package compilation, caching, pre-instantiation, and HTTP dispatch.
pub struct PluginHostManager {
    engine: Arc<HostEngine>,
    cache: Arc<CompileCache>,
    packages: RwLock<HashMap<String, Arc<PackageInstancePre>>>,
}

impl std::fmt::Debug for PluginHostManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginHostManager")
            .field("cache", &self.cache)
            .finish_non_exhaustive()
    }
}

impl PluginHostManager {
    /// Create a new plugin host manager.
    pub fn new(engine: Arc<HostEngine>, cache: Arc<CompileCache>) -> Self {
        Self {
            engine,
            cache,
            packages: RwLock::new(HashMap::new()),
        }
    }

    /// Load and pre-instantiate a WebAssembly package component.
    pub async fn load_package(
        &self,
        slug: &str,
        version: &str,
        wasm_bytes: &[u8],
        limits: Option<PackageLimits>,
    ) -> Result<Arc<PackageInstancePre>, PluginHostError> {
        let limits = limits.unwrap_or_default();

        let component = self
            .cache
            .get_or_compile(self.engine.engine(), slug, wasm_bytes)?;

        let mut linker = Linker::<PluginCtx>::new(self.engine.engine());
        wasmtime_wasi::p2::add_to_linker_async(&mut linker)?;
        wasmtime_wasi_http::p2::add_only_http_to_linker_async(&mut linker)?;

        let instance_pre = linker
            .instantiate_pre(&component)
            .map_err(|e| PluginHostError::Instantiation(slug.to_string(), e.to_string()))?;

        let pre = ProxyPre::new(instance_pre)
            .map_err(|e| PluginHostError::Instantiation(slug.to_string(), e.to_string()))?;

        let package = Arc::new(PackageInstancePre {
            slug: slug.to_string(),
            version: version.to_string(),
            limits,
            metrics: Arc::new(PluginMetrics::new()),
            component,
            pre,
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

        let mut store = Store::new(
            self.engine.engine(),
            PluginCtx::new(package.slug.clone(), package.version.clone()),
        );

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

        // Guard against any infinite execution with host timeout
        let timeout_duration = std::time::Duration::from_millis(
            package.limits.http_timeout_s.saturating_mul(1000).max(500),
        );

        let receiver_result = match tokio::time::timeout(timeout_duration, receiver).await {
            Ok(res) => res,
            Err(_) => {
                task.abort();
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
