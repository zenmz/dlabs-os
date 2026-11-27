//! Local contact names (my private override for a contact's nickname): never CRDT-synced,
//! so private labels cannot leak to the swarm via `ContactSyncProto`.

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

    pub(crate) fn keys(&self) -> std::collections::BTreeSet<String> {
        self.data.names.keys().cloned().collect()
    }

    /// Sets the override; an empty or `None` name removes the entry.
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
            .context("write local_names.json")
    }
}
