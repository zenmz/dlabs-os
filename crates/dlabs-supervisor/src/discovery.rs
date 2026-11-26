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

/// Scans `root` for all declared units, plus `widgets/` and `plugins/` of every other package root (writable installs).
/// Units of an extra root resolve `{ROOT}`/`{RUNTIME}` against that root, so they never write into a read-only bundle.
pub fn scan_manifests(root: &Path, package_roots: &[PathBuf]) -> DiscoveryResult {
    let mut all_units = Vec::new();

    let extra_roots = package_roots.iter().map(PathBuf::as_path).filter(|extra| *extra != root);
    for package_root in std::iter::once(root).chain(extra_roots) {
        // 1. widgets/*/manifest.json
        for path in scan_folder_manifests(&package_root.join("widgets")) {
            if let Ok(bytes) = std::fs::read(&path) {
                all_units.extend(from_manifest(package_root, &path, Origin::Widget, &bytes));
            }
        }

        // 2. plugins/*/manifest.json
        for path in scan_folder_manifests(&package_root.join("plugins")) {
            if let Ok(bytes) = std::fs::read(&path) {
                all_units.extend(from_manifest(package_root, &path, Origin::Plugin, &bytes));
            }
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn write_daemon(dir: &Path, slug: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let manifest = serde_json::json!({ "slug": slug, "daemon": { "program": ["{RUNTIME}/bin/run"] } });
        std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    }

    #[test]
    fn installed_root_units_are_found_and_run_from_that_root() {
        let temp = tempfile::tempdir().unwrap();
        let bundle = temp.path().join("bundle");
        let installed = temp.path().join("installed");
        write_daemon(&bundle.join("plugins/Shipped"), "shipped");
        write_daemon(&installed.join("widgets/Extra"), "extra");
        write_daemon(&installed.join("plugins/Clash"), "shipped");

        let found = scan_manifests(&bundle, &[bundle.clone(), installed.clone()]);
        let unit = |slug: &str| found.units.iter().find(|u| u.slug == slug && u.broken.is_none()).unwrap();

        assert_eq!(unit("shipped").manifest_path, bundle.join("plugins/Shipped/manifest.json"), "bundle wins a clash");
        let extra = unit("extra");
        assert_eq!(extra.program[0], installed.join("storage/daemons/extra").join("bin/run").to_string_lossy());
        assert_eq!(extra.cwd, installed.join("widgets/Extra/daemon/extra"));
        assert_eq!(found.units.iter().filter(|u| u.broken.is_some()).count(), 1, "the installed duplicate is flagged");
    }
}
