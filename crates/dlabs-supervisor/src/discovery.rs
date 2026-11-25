//! Discovery engine scanning manifest locations and constructing units.

use crate::unit::{from_manifest, Origin, Unit};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tracing::{debug, warn};

/// Result of a discovery scan across all 5 manifest sources.
#[derive(Debug, Clone)]
pub struct DiscoveryResult {
    pub units: Vec<Unit>,
    pub missing_dependencies: Vec<String>,
}

/// Scans the given repository root directory for all declared units.
pub fn scan_manifests(root: &Path) -> DiscoveryResult {
    let mut all_units = Vec::new();

    // 1. widgets/*/manifest.json
    let widget_manifests = scan_folder_manifests(&root.join("widgets"));
    for path in widget_manifests {
        if let Ok(bytes) = std::fs::read(&path) {
            all_units.extend(from_manifest(root, &path, Origin::Widget, &bytes));
        }
    }

    // 2. plugins/*/manifest.json
    let plugin_manifests = scan_folder_manifests(&root.join("plugins"));
    for path in plugin_manifests {
        if let Ok(bytes) = std::fs::read(&path) {
            all_units.extend(from_manifest(root, &path, Origin::Plugin, &bytes));
        }
    }

    // 3. daemons/*/manifest.json
    let core_manifests = scan_folder_manifests(&root.join("daemons"));
    for path in core_manifests {
        if let Ok(bytes) = std::fs::read(&path) {
            all_units.extend(from_manifest(root, &path, Origin::Core, &bytes));
        }
    }

    // 4. daemons/drunner/units.d/*.json
    let repo_dropins = scan_units_d(&root.join("daemons").join("drunner").join("units.d"));
    for path in repo_dropins {
        if let Ok(bytes) = std::fs::read(&path) {
            all_units.extend(from_manifest(root, &path, Origin::Repo, &bytes));
        }
    }

    // 5. storage/daemons/drunner/units.d/*.json
    let runtime_dropins = scan_units_d(&root.join("storage").join("daemons").join("drunner").join("units.d"));
    for path in runtime_dropins {
        if let Ok(bytes) = std::fs::read(&path) {
            all_units.extend(from_manifest(root, &path, Origin::Runtime, &bytes));
        }
    }

    // Check slug collisions: if two manifests declare the exact same slug, report error
    let mut seen: HashMap<String, PathBuf> = HashMap::new();
    for u in &mut all_units {
        if let Some(prev) = seen.get(&u.slug) {
            warn!(slug = %u.slug, prev = ?prev, current = ?u.manifest_path, "slug collision detected between two manifests");
            u.broken = Some(format!(
                "slug collision with declaration in {}",
                prev.display()
            ));
        } else {
            seen.insert(u.slug.clone(), u.manifest_path.clone());
        }
    }

    // Check missing dependencies
    let available_slugs: HashSet<&str> = seen.keys().map(String::as_str).collect();
    let mut missing = Vec::new();
    for u in &all_units {
        for req in &u.requires {
            if !available_slugs.contains(req.as_str()) && !missing.contains(req) {
                missing.push(req.clone());
            }
        }
    }

    debug!(count = all_units.len(), missing = ?missing, "manifest scan completed");
    DiscoveryResult {
        units: all_units,
        missing_dependencies: missing,
    }
}

fn scan_folder_manifests(parent: &Path) -> Vec<PathBuf> {
    let mut manifests = Vec::new();
    if let Ok(entries) = std::fs::read_dir(parent) {
        for entry in entries.flatten() {
            let manifest = entry.path().join("manifest.json");
            if manifest.is_file() {
                manifests.push(manifest);
            }
        }
    }
    manifests.sort();
    manifests
}

fn scan_units_d(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().map(|e| e == "json").unwrap_or(false) {
                files.push(p);
            }
        }
    }
    files.sort();
    files
}
