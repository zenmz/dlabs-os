//! Package roots: the shipped read-only bundle and the writable install target.

use serde_json::Value;
use std::path::{Path, PathBuf};

/// Package folders scanned under every root.
pub const PACKAGE_KINDS: [&str; 2] = ["plugins", "widgets"];

/// Where packages live: built-ins shipped under `bundle`, user installs under `installed` (one directory in a dev checkout).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackageRoots<'a> {
    /// Root holding the shipped built-in `plugins/` + `widgets/`.
    pub bundle: &'a Path,
    /// Writable root receiving installed `plugins/` + `widgets/`.
    pub installed: &'a Path,
}

impl<'a> PackageRoots<'a> {
    #[must_use]
    pub const fn new(bundle: &'a Path, installed: &'a Path) -> Self {
        Self { bundle, installed }
    }

    /// Bundle and installs share one directory (dev checkout, tests, `--workspace`).
    #[must_use]
    pub const fn single(root: &'a Path) -> Self {
        Self { bundle: root, installed: root }
    }

    /// Whether installs land outside the bundle, making every bundled package read-only.
    #[must_use]
    pub fn is_split(self) -> bool {
        self.bundle != self.installed
    }

    /// Distinct roots, bundle first so a built-in wins a slug clash.
    pub fn roots(self) -> impl Iterator<Item = &'a Path> {
        std::iter::once(self.bundle).chain(self.is_split().then_some(self.installed))
    }

    /// `{root}/{kind}` for every distinct root, bundle first.
    pub fn kind_dirs(self, kind: &str) -> impl Iterator<Item = PathBuf> {
        self.roots().map(move |root| root.join(kind))
    }

    /// Owned copies of the distinct roots, bundle first.
    #[must_use]
    pub fn to_vec(self) -> Vec<PathBuf> {
        self.roots().map(Path::to_path_buf).collect()
    }

    /// Whether `package_dir` sits in the bundle root.
    #[must_use]
    pub fn in_bundle(self, package_dir: &Path) -> bool {
        PACKAGE_KINDS.iter().any(|kind| package_dir.parent() == Some(&self.bundle.join(kind)))
    }

    /// Whether a package found at `package_dir` with `manifest` is a built-in: shipped read-only, or `protected` in a shared root.
    #[must_use]
    pub fn is_builtin(self, package_dir: &Path, manifest: &Value) -> bool {
        self.in_bundle(package_dir) && (self.is_split() || manifest.get("protected").and_then(Value::as_bool) == Some(true))
    }

    /// Whether a package takes part in this install: a shipped built-in, a package in the writable root, or a
    /// checkout package the owner enabled by name (`packages.enabled`).
    #[must_use]
    pub fn is_enabled(self, package_dir: &Path, manifest: &Value) -> bool {
        self.is_enabled_with(package_dir, manifest, &enabled_slugs())
    }

    /// [`Self::is_enabled`] against an explicit allowlist, for tests and callers that already read the setting.
    ///
    /// The default-only rule applies to a raw checkout (`.git` beside `plugins/`), where every package in the
    /// repository would otherwise look installed. Tests and temporary workspaces keep every package enabled.
    #[must_use]
    pub fn is_enabled_with(self, package_dir: &Path, manifest: &Value, enabled: &std::collections::HashSet<String>) -> bool {
        if !self.in_bundle(package_dir) {
            return true;
        }
        if self.is_builtin(package_dir, manifest) {
            return true;
        }
        if !self.bundle.join(".git").exists() || std::env::var_os("DLABS_ALL_PACKAGES").is_some() {
            return true;
        }
        manifest
            .get("slug")
            .and_then(Value::as_str)
            .is_some_and(|slug| enabled.contains(&slug.to_ascii_lowercase()))
    }
}

/// Slugs enabled by name in the `packages.enabled` setting (`DLABS_ENABLE_PACKAGES`, comma separated).
#[must_use]
pub fn enabled_slugs() -> std::collections::HashSet<String> {
    std::env::var("DLABS_ENABLE_PACKAGES")
        .map(|raw| {
            raw.split(',')
                .map(|slug| slug.trim().to_ascii_lowercase())
                .filter(|slug| !slug.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn single_root_scans_once() {
        let root = Path::new("/repo");
        let roots = PackageRoots::single(root);
        assert!(!roots.is_split());
        assert_eq!(roots.kind_dirs("plugins").collect::<Vec<_>>(), vec![PathBuf::from("/repo/plugins")]);
    }

    #[test]
    fn split_roots_scan_bundle_first() {
        let roots = PackageRoots::new(Path::new("/app/bundle"), Path::new("/data/workspace"));
        assert_eq!(
            roots.kind_dirs("widgets").collect::<Vec<_>>(),
            vec![PathBuf::from("/app/bundle/widgets"), PathBuf::from("/data/workspace/widgets")]
        );
    }

    #[test]
    fn builtin_means_shipped_or_protected() {
        let split = PackageRoots::new(Path::new("/app/bundle"), Path::new("/data/workspace"));
        let plain = json!({ "slug": "x" });
        let protected = json!({ "slug": "x", "protected": true });
        assert!(split.is_builtin(Path::new("/app/bundle/plugins/X"), &plain));
        assert!(!split.is_builtin(Path::new("/data/workspace/plugins/X"), &protected));

        let dev = PackageRoots::single(Path::new("/repo"));
        assert!(dev.is_builtin(Path::new("/repo/widgets/X"), &protected));
        assert!(!dev.is_builtin(Path::new("/repo/widgets/X"), &plain));
    }

    #[test]
    fn a_raw_checkout_loads_only_defaults_and_enabled_slugs() {
        let root = std::env::temp_dir().join(format!("dlabs-roots-{}", std::process::id()));
        std::fs::create_dir_all(root.join("plugins/DCode")).unwrap();
        std::fs::write(root.join(".git"), "").unwrap();
        let dev = PackageRoots::single(&root);
        let plain = json!({ "slug": "dcode" });
        let protected = json!({ "slug": "dsystem", "protected": true });
        let none = std::collections::HashSet::new();
        assert!(!dev.is_enabled_with(&root.join("plugins/DCode"), &plain, &none));
        assert!(dev.is_enabled_with(&root.join("plugins/DSystem"), &protected, &none));

        let enabled: std::collections::HashSet<String> = ["dcode".to_string()].into();
        assert!(dev.is_enabled_with(&root.join("plugins/DCode"), &plain, &enabled));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_installed_copy_is_always_enabled() {
        let split = PackageRoots::new(Path::new("/app/bundle"), Path::new("/data/workspace"));
        let plain = json!({ "slug": "dnote" });
        let none = std::collections::HashSet::new();
        assert!(split.is_enabled_with(Path::new("/data/workspace/plugins/DNote"), &plain, &none));
        assert!(split.is_enabled_with(Path::new("/app/bundle/plugins/DSystem"), &plain, &none));
    }
}
