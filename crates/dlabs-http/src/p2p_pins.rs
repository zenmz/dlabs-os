//! Core registry of blob sources whose hashes must stay pinned in the P2P blob store.

use crate::AppState;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use dlabs_p2p::P2pHandle;
use dlabs_plugin_host::PluginHostManager;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::sync::{Arc, RwLock};

type BoxFuture<T> = std::pin::Pin<Box<dyn Future<Output = T> + Send + 'static>>;
pub type PinSource = Arc<dyn Fn() -> BoxFuture<Result<Vec<String>, String>> + Send + Sync>;

/// Registry mirroring upstream `App\Support\PinnedBlobRegistry`.
#[derive(Default)]
pub struct PinnedBlobRegistry {
    sources: RwLock<Vec<(String, PinSource)>>,
}

impl std::fmt::Debug for PinnedBlobRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PinnedBlobRegistry").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinSyncReport {
    pub required: usize,
    pub newly_pinned: usize,
    pub extra: usize,
    pub pruned: usize,
    pub warnings: Vec<String>,
}

impl PinnedBlobRegistry {
    pub fn register(&self, label: impl Into<String>, source: PinSource) {
        let label = label.into();
        if let Ok(mut sources) = self.sources.write() {
            sources.retain(|(existing, _)| existing != &label);
            sources.push((label, source));
        }
    }

    pub fn sources(&self) -> Vec<(String, PinSource)> {
        self.sources.read().map(|s| s.clone()).unwrap_or_default()
    }

    /// Collects wanted blob ids currently present in `p2p`, then pins any missing ones (and optionally prunes extra).
    pub async fn sync(&self, p2p: &P2pHandle, prune: bool) -> PinSyncReport {
        let mut wanted: BTreeSet<String> = BTreeSet::new();
        let mut warnings = Vec::new();
        for (label, source) in self.sources() {
            match source().await {
                Ok(ids) => {
                    for id in ids {
                        if !id.is_empty() && p2p.blob_has(&id) {
                            wanted.insert(id);
                        }
                    }
                }
                Err(err) => warnings.push(format!("Failed to read blobs relied on by {label}: {err}")),
            }
        }
        let current: BTreeSet<String> = p2p.blob_pins().into_iter().collect();
        let missing: Vec<String> = wanted.difference(&current).cloned().collect();
        let extra: Vec<String> = current.difference(&wanted).cloned().collect();
        let mut newly_pinned = 0;
        for id in &missing {
            if p2p.blob_pin(id, true).unwrap_or(false) {
                newly_pinned += 1;
            }
        }
        let mut pruned = 0;
        if prune {
            if warnings.is_empty() {
                for id in &extra {
                    if p2p.blob_pin(id, false).unwrap_or(false) {
                        pruned += 1;
                    }
                }
            } else {
                warnings.push("Refused to prune pins because one or more pin sources reported errors.".to_string());
            }
        }
        PinSyncReport { required: wanted.len(), newly_pinned, extra: extra.len(), pruned, warnings }
    }
}

/// Queries every loaded package's `"pinned-blobs"` (`list`) extension plus any custom registered sources.
pub async fn collect_package_pins(manager: &PluginHostManager) -> Result<Vec<String>, String> {
    collect_package_pins_for_declared(manager, &BTreeSet::new()).await
}

async fn collect_package_pins_for_declared(
    manager: &PluginHostManager,
    declared_providers: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let loaded = manager.loaded_packages().await;
    let mut loaded_slugs = BTreeSet::new();
    let mut ids = Vec::new();

    for pkg in loaded {
        loaded_slugs.insert(pkg.slug.clone());
        match manager.dispatch_extension(&pkg.slug, "pinned-blobs", "list", "{}").await {
            Ok(raw) => {
                let val: Value = serde_json::from_str(&raw)
                    .map_err(|err| format!("package '{}' returned invalid pinned-blobs JSON: {err}", pkg.slug))?;
                let arr = val
                    .get("blobs")
                    .and_then(Value::as_array)
                    .ok_or_else(|| format!("package '{}' pinned-blobs response missing 'blobs' array", pkg.slug))?;
                ids.extend(arr.iter().filter_map(Value::as_str).map(str::to_string));
            }
            Err(err) => {
                if declared_providers.contains(&pkg.slug) {
                    return Err(format!("package '{}' pinned-blobs extension failed: {err}", pkg.slug));
                }
                tracing::warn!(package = %pkg.slug, %err, "pinned-blobs extension failed; this sync does not protect its blobs");
            }
        }
    }

    for missing in declared_providers.difference(&loaded_slugs) {
        return Err(format!("package '{missing}' declares pinned-blobs but is not loaded"));
    }

    Ok(ids)
}

fn declared_pin_providers(state: &AppState) -> BTreeSet<String> {
    let mut providers = BTreeSet::new();
    for kind in dlabs_config::PACKAGE_KINDS {
        for (_, manifest) in crate::packages::manifest::scan_raw_packages(state.package_roots(), kind) {
            let provides = manifest
                .get("extensions")
                .and_then(|ext| ext.get("provides"))
                .and_then(Value::as_array)
                .is_some_and(|items| items.iter().any(|v| v.as_str() == Some("pinned-blobs")));
            if provides && let Some(slug) = manifest.get("slug").and_then(Value::as_str) {
                providers.insert(slug.to_string());
            }
        }
    }
    providers
}

#[derive(Debug, Default, Deserialize)]
pub struct SyncPinsBody {
    #[serde(default)]
    pub prune: bool,
}

/// `POST /api/p2p/blobs/pins/sync`: aligns P2P blob pins with loaded package in-flight sources (like `p2p:blob-pins:sync`).
pub async fn sync_blob_pins(State(state): State<AppState>, body: Option<Json<SyncPinsBody>>) -> Response {
    let Some(p2p) = state.p2p_node.as_ref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "P2P node is unavailable" }))).into_response();
    };
    ensure_package_source(&state);
    let prune = body.is_some_and(|Json(b)| b.prune);
    let report = state.pinned_blobs.sync(p2p, prune).await;
    (StatusCode::OK, Json(report)).into_response()
}

/// Binds the loaded packages' `"pinned-blobs"` extension to `state.pinned_blobs`, replacing an older binding.
pub fn ensure_package_source(state: &AppState) {
    let Some(manager) = state.plugin_manager.clone() else { return };
    let declared = declared_pin_providers(state);
    state.pinned_blobs.register(
        "package pinned-blobs",
        Arc::new(move || {
            let manager = Arc::clone(&manager);
            let declared = declared.clone();
            Box::pin(async move { collect_package_pins_for_declared(&manager, &declared).await })
        }),
    );
}

/// Pins what the loaded packages rely on once the node and packages are up, as upstream `P2pListen` does.
pub async fn sync_at_boot(state: &AppState) {
    let Some(p2p) = state.p2p_node.clone() else { return };
    ensure_package_source(state);
    let report = state.pinned_blobs.sync(&p2p, false).await;
    if report.warnings.is_empty() {
        tracing::info!(required = report.required, newly_pinned = report.newly_pinned, "p2p blob pins synced at boot");
    } else {
        tracing::warn!(warnings = ?report.warnings, "p2p blob pins sync at boot reported problems");
    }
}
