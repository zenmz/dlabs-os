//! Kontak yang di-pin ("auto-connect") — preferensi LOKAL node ini saja, TIDAK
//! di-CRDT-sync ke peer manapun (beda dari `ContactStore.trusted`). Persist file JSON
//! sendiri (pola sama `Settings`/`config.json`) supaya daemon — bukan browser — jadi
//! sumber kebenaran & pelaku background dial, tetap jalan walau browser ditutup. Lihat
//! docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md §2b utk alasan lengkap kenapa ini
//! bukan field CRDT: "aku mau connect ke X" bukan fakta yang perlu disebar ke X.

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
            .context("tulis pinned_contacts.json")
    }
}

// --- HTTP -------------------------------------------------------------------
// Sengaja DI LUAR namespace /crdt/* — ini bukan state CRDT, taruh di bawah
// /crdt/contacts akan menyesatkan (implikasi ikut sync ke peer).

pub(crate) async fn list_pins(State(node): State<Node>) -> impl IntoResponse {
    let pinned = node.pins.lock().await.list();
    Json(json!({ "pinned": pinned }))
}

/// Status koneksi keep-alive tiap pin (WS-C) — connected/path/last_ok. Dipakai FE utk
/// membedakan "auto-connect (tersambung)" vs "auto-connect (menyambung)" vs kontak biasa.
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
