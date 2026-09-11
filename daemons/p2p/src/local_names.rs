//! Nama lokal kontak ("override nickname-KU untuk si X") — preferensi LOKAL node ini
//! saja, PRIVAT, TIDAK di-CRDT-sync ke peer (pola identik `pins.rs`/`trust.rs`).
//!
//! Kalau field ini hidup di `ContactStore` (CRDT Automerge) alih-alih di sini, dua cacat
//! nyata terbuka: (1) PRIVASI BOCOR — label pribadi (mis. "mantan") ikut ter-broadcast ke
//! seluruh swarm lewat full-merge `ContactSyncProto`; (2) SPOOFABLE + saling-timpa LWW
//! lintas node. Nama yang MEMANG disebar = `nickname` (self-asserted pemiliknya sendiri,
//! tetap di CRDT, sah sbg atribut directory generik) — `local_name` murni penilaian sepihak
//! sisi kita. Lihat docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::util::atomic_write;

#[derive(Serialize, Deserialize, Default)]
struct LocalNameFile {
    #[serde(default)]
    names: BTreeMap<String, String>,
}

pub(crate) struct LocalNameStore {
    path: PathBuf,
    data: LocalNameFile,
}

impl LocalNameStore {
    pub(crate) fn load_or_create(path: &Path) -> Self {
        let data = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            data,
        }
    }

    pub(crate) fn get(&self, id: &str) -> Option<String> {
        self.data.names.get(id).cloned()
    }

    /// Set/hapus override. `name` kosong/None → hapus entri.
    pub(crate) fn set(&mut self, id: &str, name: Option<&str>) -> Result<()> {
        match name.map(str::trim).filter(|s| !s.is_empty()) {
            Some(n) => {
                self.data.names.insert(id.to_string(), n.to_string());
            }
            None => {
                self.data.names.remove(id);
            }
        }
        atomic_write(&self.path, &serde_json::to_vec_pretty(&self.data)?)
            .context("tulis local_names.json")
    }
}
