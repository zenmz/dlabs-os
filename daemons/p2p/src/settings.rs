//! `config.json` — relay custom, presence cache, trust list CA komunitas. Buta domain.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::util::atomic_write;

#[derive(Serialize, Deserialize, Default, Clone)]
pub(crate) struct Settings {
    #[serde(default)]
    pub(crate) relay_mode: Option<String>,
    #[serde(default)]
    pub(crate) relay_url: Option<String>,
    #[serde(default)]
    pub(crate) direct_addrs: std::collections::HashMap<String, Vec<String>>,
    #[serde(default)]
    pub(crate) presence_url: Option<String>,
    #[serde(default)]
    pub(crate) presence_name: Option<String>,
    #[serde(default)]
    pub(crate) trusted_ca_pubkeys: Vec<String>,
}

impl Settings {
    pub(crate) fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        atomic_write(path, &serde_json::to_vec_pretty(self)?).context("tulis config")?;
        Ok(())
    }
}
