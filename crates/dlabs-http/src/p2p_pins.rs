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
            for id in &extra {
                if p2p.blob_pin(id, false).unwrap_or(false) {
                    pruned += 1;
                }
            }
        }
        PinSyncReport { required: wanted.len(), newly_pinned, extra: extra.len(), pruned, warnings }
    }
}

/// Queries every loaded package's `"pinned-blobs"` (`list`) extension plus any custom registered sources.
pub async fn collect_package_pins(manager: &PluginHostManager) -> Result<Vec<String>, String> {
    let mut ids = Vec::new();
    for pkg in manager.loaded_packages().await {
        if let Ok(raw) = manager.dispatch_extension(&pkg.slug, "pinned-blobs", "list", "{}").await
            && let Ok(val) = serde_json::from_str::<Value>(&raw)
            && let Some(arr) = val.get("blobs").and_then(Value::as_array)
        {
            ids.extend(arr.iter().filter_map(Value::as_str).map(str::to_string));
        }
    }
    Ok(ids)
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
    let registry = PinnedBlobRegistry::default();
    if let Some(manager) = state.plugin_manager.clone() {
        registry.register(
            "package pinned-blobs",
            Arc::new(move || {
                let manager = Arc::clone(&manager);
                Box::pin(async move { collect_package_pins(&manager).await })
            }),
        );
    }
    let prune = body.is_some_and(|Json(b)| b.prune);
    let report = registry.sync(p2p, prune).await;
    (StatusCode::OK, Json(report)).into_response()
}
