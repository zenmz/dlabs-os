//! Pinned ("auto-connect") contacts: local-only, never CRDT-synced; the daemon owns them
//! so background dialing keeps working with the browser closed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use axum::{
    extract::{Path as AxPath, State},
    response::IntoResponse,
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::state::Node;
use crate::util::atomic_write;

#[derive(Serialize, Deserialize, Default)]
struct PinFile {
    #[serde(default)]
    pinned: BTreeSet<String>,
}

pub(crate) struct PinStore {
    path: PathBuf,
    data: PinFile,
}

impl PinStore {
    pub(crate) fn load_or_create(path: &Path) -> Self {
        let data = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { path: path.to_path_buf(), data }
    }

    pub(crate) fn list(&self) -> Vec<String> {
        self.data.pinned.iter().cloned().collect()
    }

    pub(crate) fn set(&mut self, id: &str, pinned: bool) -> Result<()> {
        if pinned {
            self.data.pinned.insert(id.to_string());
        } else {
            self.data.pinned.remove(id);
        }
        atomic_write(&self.path, &serde_json::to_vec_pretty(&self.data)?)
            .context("write pinned_contacts.json")
    }
}

// Kept outside /crdt/*: this is not CRDT state.

pub(crate) async fn list_pins(State(node): State<Node>) -> impl IntoResponse {
    let pinned = node.pins.lock().await.list();
    Json(json!({ "pinned": pinned }))
}

/// Keep-alive link status per pin: connected/path/last_ok.
pub(crate) async fn pins_status(State(node): State<Node>) -> impl IntoResponse {
    let links = node.pinned_links.lock().await;
    let out: Vec<_> = links
        .iter()
        .map(|(peer, l)| {
            json!({ "peer": peer, "connected": l.connected, "path": l.path, "last_ok": l.last_ok })
        })
        .collect();
    Json(json!({ "links": out }))
}

#[derive(Deserialize)]
pub(crate) struct SetPinReq {
    pinned: bool,
}

pub(crate) async fn set_pin(
    State(node): State<Node>,
    AxPath(endpoint_id): AxPath<String>,
    Json(req): Json<SetPinReq>,
) -> impl IntoResponse {
    let mut store = node.pins.lock().await;
    match store.set(&endpoint_id, req.pinned) {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(e) => crate::util::bad_request(&e.to_string()),
    }
}
