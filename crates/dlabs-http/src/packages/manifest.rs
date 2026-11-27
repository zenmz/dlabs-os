//! Package manifest parser and scanner for `plugins/` and `widgets/`.

use dlabs_config::PackageRoots;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Package manifest contract matching DLabsOS specification.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackageManifest {
    pub slug: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compat: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headless: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surfaces: Option<Vec<Value>>,
    #[serde(rename = "apiBase", skip_serializing_if = "Option::is_none")]
    pub api_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provision: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daemon: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daemons: Option<Vec<Value>>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

/// Scans a directory pattern (e.g. `plugins/*/manifest.json`) and parses valid manifests.
pub fn scan_manifests_in_dir(parent_dir: &Path) -> Vec<PackageManifest> {
    let mut manifests = Vec::new();

    let Ok(entries) = std::fs::read_dir(parent_dir) else {
        return manifests;
    };

    let mut dir_paths = Vec::new();
    for entry in entries.flatten() {
        if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
            dir_paths.push(entry.path());
        }
    }
    dir_paths.sort();

    for dir in dir_paths {
        let manifest_path = dir.join("manifest.json");
        if manifest_path.is_file()
            && let Ok(content) = std::fs::read_to_string(&manifest_path)
            && let Ok(manifest) = serde_json::from_str::<PackageManifest>(&content)
            && !manifest.slug.trim().is_empty()
        {
            manifests.push(manifest);
        }
    }

    manifests
}

/// `(package_dir, raw manifest)` of every `{root}/{kind}/*/manifest.json` with a slug, bundle root first;
/// a slug already seen shadows later copies so a built-in wins over an install.
pub fn scan_raw_packages(roots: PackageRoots<'_>, kind: &str) -> Vec<(PathBuf, Value)> {
    let mut seen = HashSet::new();
    let mut packages = Vec::new();

    for parent_dir in roots.kind_dirs(kind) {
        let Ok(entries) = std::fs::read_dir(&parent_dir) else {
            continue;
        };
        let mut dir_paths: Vec<PathBuf> = entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|ft| ft.is_dir()))
            .map(|entry| entry.path())
            .collect();
        dir_paths.sort();

        for dir in dir_paths {
            let Some(json_val) = read_manifest_value(&dir) else { continue };
            if !roots.is_enabled(&dir, &json_val) {
                continue;
            }
            if let Some(slug) = json_val.get("slug").and_then(Value::as_str)
                && seen.insert(slug.to_string())
            {
                packages.push((dir, json_val));
            }
        }
    }

    packages
}

fn read_manifest_value(dir: &Path) -> Option<Value> {
    let content = std::fs::read_to_string(dir.join("manifest.json")).ok()?;
    serde_json::from_str::<Value>(&content).ok()
}
