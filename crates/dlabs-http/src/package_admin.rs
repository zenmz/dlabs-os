//! Host side of the guest `packages` admin hostcalls: installed-package scan, core packer, core installer, node capabilities.

use crate::router::AppState;
use async_trait::async_trait;
use dlabs_config::PackageRoots;
use dlabs_plugin_host::capabilities::packages::PackageAdmin;
use dlabs_plugin_host::installer::{InstallOptions, PackageArchive, PackageInstaller};
use dlabs_plugin_host::PluginHostManager;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

const RUNNER_PROBE_TIMEOUT: Duration = Duration::from_millis(500);

pub struct HostPackageAdmin {
    /// Holds no plugin manager: the manager owns this admin through its services.
    state: AppState,
    manager: Weak<PluginHostManager>,
}

impl std::fmt::Debug for HostPackageAdmin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostPackageAdmin").field("state", &self.state).finish_non_exhaustive()
    }
}

/// Installs the package admin on the plugin manager of `state`; no-op without one.
pub async fn attach(state: &AppState) {
    let Some(manager) = &state.plugin_manager else { return };
    let admin = HostPackageAdmin {
        state: AppState { plugin_manager: None, ..state.clone() },
        manager: Arc::downgrade(manager),
    };
    manager.services().set_package_admin(Arc::new(admin)).await;
}

/// `ProtectedPackage::fromManifest`: only a literal `true` protects.
fn manifest_protected(manifest: &Value) -> bool {
    manifest.get("protected") == Some(&Value::Bool(true))
}

fn isset(manifest: &Value, key: &str) -> bool {
    manifest.get(key).is_some_and(|v| !v.is_null())
}

fn scalar(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

struct Found {
    kind: &'static str,
    dir: PathBuf,
    manifest: Value,
}

/// Every installed package with a readable manifest, bundle root first so a built-in wins a slug clash.
fn scan(roots: PackageRoots<'_>) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for root in roots.roots() {
        for (dir, kind) in [("plugins", "plugin"), ("widgets", "widget")] {
            let Ok(entries) = std::fs::read_dir(root.join(dir)) else { continue };
            let mut folders: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            folders.sort();
            for folder in folders {
                let Ok(raw) = std::fs::read_to_string(folder.join("manifest.json")) else { continue };
                let Ok(manifest) = serde_json::from_str::<Value>(&raw) else { continue };
                let Some(slug) = manifest.get("slug").and_then(Value::as_str) else { continue };
                if found.iter().any(|f| f.manifest.get("slug").and_then(Value::as_str) == Some(slug)) {
                    continue;
                }
                found.push(Found { kind, dir: folder, manifest });
            }
        }
    }
    found
}

fn entry(roots: PackageRoots<'_>, f: &Found) -> Value {
    let slug = scalar(f.manifest.get("slug")).unwrap_or_default();
    json!({
        "kind": f.kind,
        "slug": slug,
        "name": scalar(f.manifest.get("name")).unwrap_or_else(|| slug.clone()),
        "version": scalar(f.manifest.get("version")),
        "folder": f.dir.file_name().map(|n| n.to_string_lossy().into_owned()),
        // A shipped read-only package is refused by the installer just like a `protected` one.
        "protected": manifest_protected(&f.manifest) || roots.is_builtin(&f.dir, &f.manifest),
        "has_daemon": isset(&f.manifest, "daemon") || isset(&f.manifest, "daemons"),
        "has_frontend": f.dir.join("frontend").is_dir(),
    })
}

/// PHP `PHP_OS_FAMILY`.
pub fn os_family() -> &'static str {
    match std::env::consts::OS {
        "macos" | "ios" => "Darwin",
        "linux" | "android" => "Linux",
        "windows" => "Windows",
        "freebsd" | "openbsd" | "netbsd" | "dragonfly" => "BSD",
        "solaris" | "illumos" => "Solaris",
        _ => "Unknown",
    }
}

/// Directories searched for the frontend toolchain: bundled `runtime/`, newest nvm node, OS package managers, then `PATH`.
pub fn build_path(workspace_root: &Path, home: Option<&Path>, process_path: Option<&std::ffi::OsStr>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let runtime = workspace_root.join("runtime");
    if runtime.is_dir() {
        dirs.push(runtime);
    }
    if let Some(home) = home
        && let Ok(entries) = std::fs::read_dir(home.join(".nvm/versions/node"))
    {
        let mut versions: Vec<PathBuf> = entries.flatten().map(|e| e.path().join("bin")).filter(|p| p.is_dir()).collect();
        versions.sort();
        dirs.extend(versions.pop());
    }
    if cfg!(target_os = "macos") {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
    } else if cfg!(target_os = "linux") {
        dirs.push(PathBuf::from("/home/linuxbrew/.linuxbrew/bin"));
    }
    match process_path {
        Some(path) => dirs.extend(std::env::split_paths(path)),
        None if !cfg!(windows) => dirs.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from)),
        None => {}
    }
    dirs
}

/// Whether `binary` is an executable in one of `dirs`; a name with a path separator is never "on PATH".
pub fn has_executable(binary: &str, dirs: &[PathBuf]) -> bool {
    if binary.is_empty() || binary.contains('/') || binary.contains('\\') {
        return false;
    }
    let names: Vec<String> = if cfg!(windows) {
        ["", ".exe", ".cmd", ".bat"].iter().map(|ext| format!("{binary}{ext}")).collect()
    } else {
        vec![binary.to_string()]
    };
    dirs.iter().any(|dir| names.iter().any(|name| is_executable(&dir.join(name))))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

impl HostPackageAdmin {
    fn roots(&self) -> PackageRoots<'_> {
        self.state.package_roots()
    }

    /// Package daemons only run under the core supervisor, so it must be listening.
    async fn runner_listening(&self) -> bool {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], self.state.config.ports.runner));
        tokio::time::timeout(RUNNER_PROBE_TIMEOUT, tokio::net::TcpStream::connect(addr))
            .await
            .is_ok_and(|connected| connected.is_ok())
    }

    fn incompatibility(&self, archive: &PackageArchive) -> Option<String> {
        if let Err(err) = archive.verify_compat(dlabs_plugin_host::CURRENT_KERNEL_VERSION) {
            return Some(err.to_string());
        }
        let (key, params) =
            dlabs_plugin_host::sdk::incompatibility(&archive.manifest, dlabs_plugin_host::sdk::SDK_VERSION)?;
        let params = params.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        Some(self.state.i18n.translate_or_key(key, &params, "en"))
    }
}

#[async_trait]
impl PackageAdmin for HostPackageAdmin {
    async fn list_installed(&self) -> Result<Value, String> {
        let roots = self.roots();
        Ok(Value::Array(scan(roots).iter().map(|f| entry(roots, f)).collect()))
    }

    async fn pack(&self, kind: &str, slug: &str) -> Result<Vec<u8>, String> {
        let dir = scan(self.roots())
            .into_iter()
            .find(|f| f.kind == kind && f.manifest.get("slug").and_then(Value::as_str) == Some(slug))
            .map(|f| f.dir)
            .ok_or_else(|| format!("{kind} {slug} is not installed"))?;
        let workspace_hint = self.state.workspace_root.clone();
        tokio::task::spawn_blocking(move || {
            let _ = PackageInstaller::build_frontend_if_missing(&dir, Some(&workspace_hint))
                .map_err(|e| e.to_string())?;
            let out = tempfile::tempdir().map_err(|e| e.to_string())?;
            let archive = PackageInstaller::pack(&dir, out.path()).map_err(|e| e.to_string())?;
            std::fs::read(archive).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }

    async fn install(&self, kind: &str, archive: &[u8]) -> Result<Value, String> {
        let mut file = tempfile::Builder::new().suffix(".dlpkg").tempfile().map_err(|e| e.to_string())?;
        file.write_all(archive).map_err(|e| e.to_string())?;
        let opened = PackageArchive::open(file.path()).map_err(|e| e.to_string())?;
        let archive_kind = if opened.is_widget { "widget" } else { "plugin" };
        if archive_kind != kind {
            return Err(format!("kind mismatch: archive is a {archive_kind}"));
        }
        if let Some(reason) = self.incompatibility(&opened) {
            return Err(reason);
        }
        let packages_dir = self.state.config.packages_data_dir();
        let opts = InstallOptions {
            // The receiver already decided on this exact artifact, which is the consent.
            force: true,
            consent_granted: true,
            kernel_version: dlabs_plugin_host::CURRENT_KERNEL_VERSION,
            packages_dir: &packages_dir,
        };
        let report = PackageInstaller::install(file.path(), self.roots(), opts).await.map_err(|e| e.to_string())?;
        let mut backend_loaded = false;
        if let Some(manager) = self.manager.upgrade() {
            let kind_dir = if report.package_type == "widget" { "widgets" } else { "plugins" };
            let package_dir = self.roots().installed.join(kind_dir).join(&report.folder_name);
            match crate::plugin_runtime::load_package_backend(&manager, &package_dir).await {
                Ok(Some(_)) => backend_loaded = true,
                Ok(None) if report.was_upgrade => {
                    manager.unload_package(&report.slug).await;
                }
                Ok(None) => {}
                Err(error) => tracing::warn!(slug = %report.slug, %error, "Transferred package backend failed to load"),
            }
            if let Some(bus) = &self.state.event_bus {
                bus.publish(dlabs_events::PluginChanged {
                    plugin_id: report.slug.clone(),
                    action: if report.was_upgrade { "updated" } else { "installed" }.to_string(),
                })
                .await;
            }
        }
        self.state.package_refresh.notify_one();
        Ok(json!({
            "type": report.package_type,
            "slug": report.slug,
            "name": report.name,
            "version": report.version,
            "folder": report.folder_name,
            "was_upgrade": report.was_upgrade,
            "backend_loaded": backend_loaded,
        }))
    }

    async fn node_capabilities(&self) -> Value {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
        let dirs = build_path(&self.state.workspace_root, home.as_deref(), std::env::var_os("PATH").as_deref());
        json!({
            "kernel_version": dlabs_plugin_host::CURRENT_KERNEL_VERSION,
            "frontend_build": has_executable("npm", &dirs),
            "daemon_runner": self.runner_listening().await,
            "os": os_family(),
            "platform": std::env::consts::OS,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_binary_that_exists_and_rejects_one_that_does_not() {
        if cfg!(windows) {
            return;
        }
        let dirs = vec![PathBuf::from("/bin"), PathBuf::from("/usr/bin")];
        assert!(has_executable("sh", &dirs));
        assert!(!has_executable("binary-that-surely-does-not-exist-4242", &dirs));
    }

    #[test]
    fn slashed_names_are_rejected() {
        let dirs = vec![PathBuf::from("/bin")];
        assert!(!has_executable("/bin/sh", &dirs));
        assert!(!has_executable("../bin/sh", &dirs));
    }

    #[test]
    fn toolchain_detection_does_not_depend_on_process_path() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("runtime");
        std::fs::create_dir_all(&bin).unwrap();
        let npm = bin.join(if cfg!(windows) { "npm.cmd" } else { "npm" });
        std::fs::write(&npm, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let dirs = build_path(root.path(), None, Some(std::ffi::OsStr::new("")));
        assert!(has_executable("npm", &dirs));
    }

    #[test]
    fn os_family_matches_php_names() {
        assert!(["Darwin", "Linux", "Windows", "BSD", "Solaris", "Unknown"].contains(&os_family()));
    }
}
