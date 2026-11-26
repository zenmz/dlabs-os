//! `config.json`: custom relay, presence cache, community CA trust list.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::util::atomic_write;

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct Settings {
    #[serde(default)]
    pub relay_mode: Option<String>,
    #[serde(default)]
    pub relay_url: Option<String>,
    #[serde(default)]
    pub direct_addrs: std::collections::HashMap<String, Vec<String>>,
    #[serde(default)]
    pub presence_url: Option<String>,
    #[serde(default)]
    pub presence_name: Option<String>,
    #[serde(default)]
    pub trusted_ca_pubkeys: Vec<String>,
}

impl Settings {
    /// Relay is off via `relay_mode: "disabled"` or `relay_url: "disabled" | "none"` (direct-only mode).
    pub fn relay_disabled(&self) -> bool {
        self.relay_mode
            .as_deref()
            .is_some_and(|m| m.eq_ignore_ascii_case("disabled"))
            || self.relay_url.as_deref().is_some_and(|u| {
                u.eq_ignore_ascii_case("disabled") || u.eq_ignore_ascii_case("none")
            })
    }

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
        atomic_write(path, &serde_json::to_vec_pretty(self)?).context("write config")?;
        Ok(())
    }
}

#[cfg(test)]
mod relay_disabled_tests {
    use super::Settings;

    #[test]
    fn relay_disabled_by_mode_or_url() {
        let with = |mode: Option<&str>, url: Option<&str>| Settings {
            relay_mode: mode.map(Into::into),
            relay_url: url.map(Into::into),
            ..Default::default()
        };
        assert!(!with(None, None).relay_disabled());
        assert!(!with(None, Some("")).relay_disabled());
        assert!(!with(None, Some("https://relay.example./")).relay_disabled());
        assert!(with(Some("Disabled"), None).relay_disabled());
        assert!(with(None, Some("none")).relay_disabled());
        assert!(with(None, Some("DISABLED")).relay_disabled());
    }
}
