//! Package archive (.dlpkg) reader, verifier, atomic installer, and packager.

use crate::permissions::{FileAccess, PackagePermissions, ProcessArgs};
use dlabs_config::{PACKAGE_KINDS, PackageRoots};
use dlabs_events::{EventBus, PluginChanged};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use hex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Protected package slugs that cannot be uninstalled.
pub const PROTECTED_SLUGS: &[&str] = &["dsystem", "core", "dlabs-core"];

/// Kernel contract version this host implements; 1.8.0 added the SDK (`sdk_version`), 1.9.0 notifications, boot hooks and `ctx.windows`.
pub const CURRENT_KERNEL_VERSION: &str = "1.9.0";

/// Error during package inspection, packing, or installation.
#[derive(Debug, Error)]
pub enum PackageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Database error during migration: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Hex decode error: {0}")]
    Hex(#[from] hex::FromHexError),

    #[error("Signature error: {0}")]
    Signature(#[from] ed25519_dalek::SignatureError),

    #[error("Invalid package: {0}")]
    InvalidPackage(String),

    #[error("Path traversal detected in archive: {0}")]
    PathTraversal(String),

    #[error("Kernel compatibility failure: {0}")]
    KernelIncompatible(String),

    #[error("SDK compatibility failure: {0}")]
    SdkIncompatible(String),

    #[error("WIT compatibility failure: {0}")]
    WitIncompatible(String),

    #[error("Signature verification failure: {0}")]
    SignatureInvalid(String),

    #[error("Package consent required for new permissions")]
    ConsentRequired(PermissionDiff),

    #[error("Package '{0}' is protected and cannot be uninstalled")]
    ProtectedPackage(String),

    #[error("Folder {folder} holds package \"{installed_slug}\"; \"{slug}\" cannot replace it.")]
    FolderOwnedByOther { folder: String, installed_slug: String, slug: String },

    #[error("Package '{0}' is built in and cannot be replaced by an installed package")]
    BuiltinPackage(String),

    #[error("Package '{0}' not found")]
    NotFound(String),

    #[error("Migration failed: {0}")]
    MigrationFailed(String),
}

/// A human-readable permission item for user consent.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionItem {
    pub category: String,
    pub title: String,
    pub detail: String,
    pub danger: String,
}

/// Comparison between previously granted permissions and newly requested permissions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PermissionDiff {
    pub has_new_permissions: bool,
    pub new_permissions: Vec<PermissionItem>,
    pub all_permissions: Vec<PermissionItem>,
}

impl PermissionDiff {
    /// Compute the difference between installed permissions and newly requested permissions.
    pub fn diff(installed: Option<&PackagePermissions>, requested: &PackagePermissions) -> Self {
        let mut new_permissions = Vec::new();
        let mut all_permissions = Vec::new();

        // 1. Process execution
        for p in &requested.process {
            let detail = match &p.args {
                ProcessArgs::Any => format!("program '{}' with any arguments", p.program),
                ProcessArgs::List(args) => {
                    format!(
                        "program '{}' with arguments: {}",
                        p.program,
                        args.join(", ")
                    )
                }
            };
            let item = PermissionItem {
                category: "process".to_string(),
                title: format!("Execute process: {}", p.program),
                detail,
                danger: "high".to_string(),
            };
            all_permissions.push(item.clone());

            let is_new = match installed {
                None => true,
                Some(inst) => {
                    let prev = inst.process.iter().find(|ip| ip.program == p.program);
                    match prev {
                        None => true,
                        Some(prev_proc) => match (&prev_proc.args, &p.args) {
                            (ProcessArgs::Any, _) => false,
                            (ProcessArgs::List(_), ProcessArgs::Any) => true,
                            (ProcessArgs::List(prev_args), ProcessArgs::List(req_args)) => {
                                !req_args.iter().all(|a| prev_args.contains(a))
                            }
                        },
                    }
                }
            };
            if is_new {
                new_permissions.push(item);
            }
        }

        // 2. File scopes
        for f in &requested.files {
            let access_str = match f.access {
                FileAccess::Read => "read-only",
                FileAccess::ReadWrite => "read-write",
            };
            let item = PermissionItem {
                category: "files".to_string(),
                title: format!("Files access: {}", f.scope),
                detail: format!("Scope '{}' ({access_str})", f.scope),
                danger: if f.access == FileAccess::ReadWrite {
                    "high".to_string()
                } else {
                    "medium".to_string()
                },
            };
            all_permissions.push(item.clone());

            let is_new = match installed {
                None => true,
                Some(inst) => {
                    let prev = inst.files.iter().find(|inf| inf.scope == f.scope);
                    match prev {
                        None => true,
                        Some(prev_file) => {
                            prev_file.access == FileAccess::Read
                                && f.access == FileAccess::ReadWrite
                        }
                    }
                }
            };
            if is_new {
                new_permissions.push(item);
            }
        }

        // 3-17. Remaining host permissions: string sets, scoped objects, and boolean capabilities
        let mut ctx = (&mut all_permissions, &mut new_permissions);

        // 3. HTTP network
        push_set_diffs(
            &mut ctx,
            &requested.http,
            installed.map(|i| &i.http),
            "http",
            "medium",
            |host| format!("Outbound HTTP network: {host}"),
            |host| format!("Connect to network host {host}"),
        );

        // 4. P2P networking and mailbox/feed scopes
        push_bool_diff(
            &mut ctx,
            requested.p2p,
            installed.is_some_and(|i| i.p2p),
            "p2p",
            "Peer-to-peer networking",
            "Participate in P2P mesh and send/receive mailbox messages",
            "medium",
        );
        push_set_diffs(
            &mut ctx,
            &requested.mailboxes,
            installed.map(|i| &i.mailboxes),
            "p2p",
            "medium",
            |app| format!("P2P mailbox access: {app}"),
            |app| format!("Send and receive P2P frames on app '{app}'"),
        );
        push_set_diffs(
            &mut ctx,
            &requested.feeds,
            installed.map(|i| &i.feeds),
            "p2p",
            "medium",
            |app| format!("P2P feed access: {app}"),
            |app| format!("Subscribe and receive P2P feed frames on app '{app}'"),
        );

        // 5. Database, key-value, settings, secrets, core, logs, i18n, bus
        push_bool_diff(
            &mut ctx,
            requested.db,
            installed.is_some_and(|i| i.db),
            "database",
            "Package database",
            "Create and query package SQLite database",
            "standard",
        );
        push_bool_diff(
            &mut ctx,
            requested.kv,
            installed.is_some_and(|i| i.kv),
            "kv",
            "Package key-value store",
            "Read and write entries in package key-value storage",
            "standard",
        );
        push_set_diffs(
            &mut ctx,
            &requested.settings,
            installed.map(|i| &i.settings),
            "settings",
            "medium",
            |key| format!("Read core setting: {key}"),
            |key| format!("Read host setting '{key}'"),
        );
        push_set_diffs(
            &mut ctx,
            &requested.secrets,
            installed.map(|i| &i.secrets),
            "secrets",
            "high",
            |sec| format!("Key vault: {sec}"),
            |sec| format!("Access key vault to {sec} data"),
        );
        push_bool_diff(
            &mut ctx,
            requested.core,
            installed.is_some_and(|i| i.core),
            "core",
            "Access core services",
            "Read workspace projects and settings",
            "standard",
        );
        push_bool_diff(
            &mut ctx,
            requested.log,
            installed.is_some_and(|i| i.log),
            "log",
            "Structured logging",
            "Write structured logs to host output",
            "standard",
        );
        push_bool_diff(
            &mut ctx,
            requested.i18n,
            installed.is_some_and(|i| i.i18n),
            "i18n",
            "Host translations",
            "Translate strings using host i18n catalogs",
            "standard",
        );
        push_bool_diff(
            &mut ctx,
            requested.bus,
            installed.is_some_and(|i| i.bus),
            "bus",
            "Event & job bus",
            "Publish package events and enqueue background jobs",
            "standard",
        );

        // 6. Elevated & mesh capabilities: packages, manage_packages, keyvault, licensing, realtime, events
        push_set_diffs(
            &mut ctx,
            &requested.packages,
            installed.map(|i| &i.packages),
            "packages",
            "medium",
            |pkg| format!("Call package extension: {pkg}"),
            |pkg| format!("Invoke extension points on package '{pkg}'"),
        );
        push_bool_diff(
            &mut ctx,
            requested.manage_packages,
            installed.is_some_and(|i| i.manage_packages),
            "packages",
            "Manage packages",
            "List, pack and install plugins and widgets on this machine",
            "high",
        );
        push_set_diffs(
            &mut ctx,
            &requested.keyvault,
            installed.map(|i| &i.keyvault),
            "keyvault",
            "high",
            |role| format!("Unlock KeyVault role: {role}"),
            |role| format!("Unlock KeyVault role '{role}' with passphrase"),
        );
        push_bool_diff(
            &mut ctx,
            requested.licensing,
            installed.is_some_and(|i| i.licensing),
            "licensing",
            "License verification store",
            "Inspect node licenses, certs, policies, and import bundles",
            "medium",
        );
        push_set_diffs(
            &mut ctx,
            &requested.realtime,
            installed.map(|i| &i.realtime),
            "realtime",
            "medium",
            |channel| format!("Publish realtime channel: {channel}"),
            |channel| format!("Broadcast events on realtime channel '{channel}'"),
        );
        push_set_diffs(
            &mut ctx,
            &requested.events,
            installed.map(|i| &i.events),
            "events",
            "standard",
            |event| format!("Subscribe bus events: {event}"),
            |event| format!("Receive host bus events matching '{event}'"),
        );

        PermissionDiff {
            has_new_permissions: !new_permissions.is_empty(),
            new_permissions,
            all_permissions,
        }
    }

    /// Adds the SDK capabilities a manifest lists; an installed legacy package already had full access, so none are new.
    #[must_use]
    pub fn with_capabilities(mut self, installed: Option<&crate::sdk::Grants>, requested: &[String]) -> Self {
        let i18n = embedded_i18n();
        for capability in requested {
            let item = PermissionItem {
                category: "sdk".to_string(),
                title: crate::sdk::label(i18n, capability, "en"),
                detail: capability.clone(),
                danger: "standard".to_string(),
            };
            self.all_permissions.push(item.clone());
            if installed.is_none_or(|grants| !grants.has(capability)) {
                self.new_permissions.push(item);
            }
        }
        self.has_new_permissions = !self.new_permissions.is_empty();
        self
    }
}

fn push_set_diffs(
    (all_permissions, new_permissions): &mut (&mut Vec<PermissionItem>, &mut Vec<PermissionItem>),
    requested_set: &std::collections::HashSet<String>,
    installed_set: Option<&std::collections::HashSet<String>>,
    category: &str,
    danger: &str,
    make_title: impl Fn(&str) -> String,
    make_detail: impl Fn(&str) -> String,
) {
    let mut sorted: Vec<&str> = requested_set.iter().map(String::as_str).collect();
    sorted.sort_unstable();
    for entry in sorted {
        let item = PermissionItem {
            category: category.to_string(),
            title: make_title(entry),
            detail: make_detail(entry),
            danger: danger.to_string(),
        };
        all_permissions.push(item.clone());
        if !installed_set.is_some_and(|existing| existing.contains(entry) || existing.contains("*")) {
            new_permissions.push(item);
        }
    }
}

fn push_bool_diff(
    (all_permissions, new_permissions): &mut (&mut Vec<PermissionItem>, &mut Vec<PermissionItem>),
    requested_flag: bool,
    installed_flag: bool,
    category: &str,
    title: &str,
    detail: &str,
    danger: &str,
) {
    if !requested_flag {
        return;
    }
    let item = PermissionItem {
        category: category.to_string(),
        title: title.to_string(),
        detail: detail.to_string(),
        danger: danger.to_string(),
    };
    all_permissions.push(item.clone());
    if !installed_flag {
        new_permissions.push(item);
    }
}

/// Represents an inspected `.dlpkg` package archive file.
#[derive(Debug, Clone)]
pub struct PackageArchive {
    pub path: PathBuf,
    pub artifact_hash: String,
    pub artifact_size: u64,
    pub manifest_hash: String,
    pub manifest: Value,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub backend: Option<String>,
    pub min_kernel: Option<String>,
    pub max_kernel: Option<String>,
    pub wit: Option<String>,
    pub is_widget: bool,
    pub permissions: PackagePermissions,
    /// Manifest `"sdk"` range; `None` for a package that predates the SDK.
    pub sdk: Option<String>,
    /// SDK capabilities listed in manifest `"permissions"` when it is a list.
    pub capabilities: Vec<String>,
    pub entries: Vec<String>,
}

impl PackageArchive {
    /// Opens and inspects a `.dlpkg` archive file from disk.
    pub fn open(path: &Path) -> Result<Self, PackageError> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        let artifact_size = metadata.len();

        // Calculate artifact sha256
        let mut hasher = Sha256::new();
        let mut f = File::open(path)?;
        let mut buf = [0u8; 8192];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let artifact_hash = hex::encode(hasher.finalize());

        let mut zip = ZipArchive::new(file)?;
        let mut entries = Vec::new();
        let mut manifest_raw: Option<Vec<u8>> = None;

        for i in 0..zip.len() {
            let entry = zip.by_index(i)?;
            let name = entry.name()?.to_string();

            // Guard against zip-slip traversal
            if name.starts_with('/') || name.starts_with('\\') || name.contains("..") {
                return Err(PackageError::PathTraversal(format!(
                    "Unsafe path in archive: '{name}'"
                )));
            }

            if name == "manifest.json" {
                let mut content = Vec::new();
                let mut reader = entry;
                reader.read_to_end(&mut content)?;
                manifest_raw = Some(content);
            }

            entries.push(name);
        }

        let manifest_bytes = manifest_raw.ok_or_else(|| {
            PackageError::InvalidPackage("manifest.json missing at archive root".to_string())
        })?;

        let manifest_hash = hex::encode(Sha256::digest(&manifest_bytes));
        let manifest: Value = serde_json::from_slice(&manifest_bytes)?;

        let slug = manifest
            .get("slug")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                PackageError::InvalidPackage("manifest.json missing 'slug'".to_string())
            })?
            .to_string();

        let name = manifest
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&slug)
            .to_string();

        let version = manifest
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("0.1.0")
            .to_string();

        let backend = manifest
            .get("backend")
            .and_then(Value::as_str)
            .map(ToString::to_string);

        let min_kernel = manifest
            .get("compat")
            .and_then(|c| c.get("min_kernel"))
            .and_then(Value::as_str)
            .map(ToString::to_string);

        let max_kernel = manifest
            .get("compat")
            .and_then(|c| c.get("max_kernel"))
            .and_then(Value::as_str)
            .map(ToString::to_string);

        let wit = manifest
            .get("wit")
            .and_then(Value::as_str)
            .map(ToString::to_string);

        let is_widget = manifest
            .get("surfaces")
            .is_some_and(|s| s.as_array().is_some_and(|arr| !arr.is_empty()) || s.get("widget").is_some())
            || manifest
                .get("category")
                .and_then(Value::as_str)
                .map(|c| c == "widget")
                .unwrap_or(false);

        let permissions = PackagePermissions::from_manifest_value(&manifest)
            .map_err(PackageError::InvalidPackage)?;
        let sdk = manifest.get("sdk").and_then(Value::as_str).map(ToString::to_string);
        let capabilities = crate::sdk::declared(&manifest);

        validate_prebuilt_frontend(&manifest, |rel| entries.iter().any(|e| e == rel))?;

        Ok(Self {
            path: path.to_path_buf(),
            artifact_hash,
            artifact_size,
            manifest_hash,
            manifest,
            slug,
            name,
            version,
            backend,
            min_kernel,
            max_kernel,
            wit,
            is_widget,
            permissions,
            sdk,
            capabilities,
            entries,
        })
    }

    /// Verifies compatibility with the host kernel version.
    pub fn verify_compat(&self, kernel_version: &str) -> Result<(), PackageError> {
        if let Some(min) = &self.min_kernel
            && compare_version(kernel_version, min).is_lt()
        {
            return Err(PackageError::KernelIncompatible(format!(
                "Package '{}' requires kernel >= {}, installed is {}",
                self.slug, min, kernel_version
            )));
        }
        if let Some(max) = &self.max_kernel
            && compare_version(kernel_version, max).is_gt()
        {
            return Err(PackageError::KernelIncompatible(format!(
                "Package '{}' only supports kernel <= {}, installed is {}",
                self.slug, max, kernel_version
            )));
        }
        Ok(())
    }

    /// Rejects a manifest whose `"sdk"` range this host does not meet or whose SDK `"permissions"` list has unknown entries.
    pub fn verify_sdk(&self, sdk_version: &str) -> Result<(), PackageError> {
        match crate::sdk::incompatibility(&self.manifest, sdk_version) {
            None => Ok(()),
            Some((key, params)) => Err(PackageError::SdkIncompatible(
                embedded_i18n().translate_params(key, params, "en").unwrap_or_else(|_| key.to_string()),
            )),
        }
    }

    /// Verifies that any WASM guest component in the archive is valid.
    pub fn verify_wit(&self) -> Result<(), PackageError> {
        if self.entries.iter().any(|e| e == "server/backend.wasm") {
            let file = File::open(&self.path)?;
            let mut zip = ZipArchive::new(file)?;
            let mut entry = zip.by_name("server/backend.wasm")?;
            let mut header = [0u8; 4];
            if entry.read_exact(&mut header).is_err() || &header != b"\0asm" {
                return Err(PackageError::WitIncompatible(
                    "server/backend.wasm is not a valid WebAssembly binary".to_string(),
                ));
            }
        }
        Ok(())
    }

    /// Verifies Ed25519 signature over release payload.
    pub fn verify_signature(
        &self,
        public_key_bytes: &[u8; 32],
        signature_bytes: &[u8; 64],
        payload_bytes: &[u8],
    ) -> Result<(), PackageError> {
        let verifying_key = VerifyingKey::from_bytes(public_key_bytes)?;
        let signature = Signature::from_bytes(signature_bytes);
        verifying_key
            .verify(payload_bytes, &signature)
            .map_err(|e| PackageError::SignatureInvalid(e.to_string()))?;
        Ok(())
    }
}

/// Native host permission map of a manifest; an SDK capability list (`"permissions": [...]`) grants no host access.
fn host_permissions(manifest: &Value) -> Result<PackagePermissions, PackageError> {
    PackagePermissions::from_manifest_value(manifest).map_err(PackageError::InvalidPackage)
}

fn embedded_i18n() -> &'static dlabs_i18n::I18n {
    static I18N: std::sync::LazyLock<dlabs_i18n::I18n> = std::sync::LazyLock::new(dlabs_i18n::I18n::default);
    &I18N
}

/// Compares version numbers like "1.3.0" vs "1.2.0".
pub fn compare_version(v1: &str, v2: &str) -> std::cmp::Ordering {
    let p1: Vec<u64> = v1.split('.').filter_map(|s| s.parse().ok()).collect();
    let p2: Vec<u64> = v2.split('.').filter_map(|s| s.parse().ok()).collect();
    p1.cmp(&p2)
}

/// Enforces P3.7: packages shipping a non-headless frontend must include prebuilt `frontend/dist` bundles.
fn validate_prebuilt_frontend(manifest: &Value, has_entry: impl Fn(&str) -> bool) -> Result<(), PackageError> {
    if manifest.get("headless").and_then(Value::as_bool) == Some(true) {
        return Ok(());
    }
    let frontend = manifest.get("frontend").and_then(Value::as_object);
    let mut checked_explicit = false;
    for key in ["dist", "cards"] {
        if let Some(path) = frontend.and_then(|f| f.get(key)).and_then(Value::as_str) {
            let norm = path.trim_start_matches('/');
            checked_explicit = true;
            if !has_entry(norm) {
                return Err(PackageError::InvalidPackage(format!(
                    "Package declares frontend.{key} = '{norm}' but it is missing from the archive; build frontend/dist before packing."
                )));
            }
        }
    }
    if checked_explicit {
        return Ok(());
    }
    if (has_entry("frontend/main.js") || has_entry("frontend/App.svelte")) && !has_entry("frontend/dist/main.js") {
        return Err(PackageError::InvalidPackage(
            "Package contains frontend source without prebuilt frontend/dist/main.js; run the package frontend build before packing.".into(),
        ));
    }
    if has_entry("frontend/cards.js") && !has_entry("frontend/dist/cards.js") {
        return Err(PackageError::InvalidPackage(
            "Package contains frontend/cards.js without prebuilt frontend/dist/cards.js; run the package frontend build before packing.".into(),
        ));
    }
    Ok(())
}

/// Refuses when a folder that folds onto `folder_name` already holds another package or a protected one.
/// macOS and Windows fold case, so a case-sensitive tree must not keep a clash they would merge.
fn assert_target_belongs_to_slug(target_base: &Path, folder_name: &str, slug: &str) -> Result<(), PackageError> {
    let fold = |name: &str| name.to_lowercase().replace(['-', '_'], "");
    let wanted = fold(folder_name);

    let Ok(entries) = std::fs::read_dir(target_base) else { return Ok(()) };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if !path.is_dir() || name.starts_with('.') || fold(&name) != wanted {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(path.join("manifest.json")) else { continue };
        let Ok(installed) = serde_json::from_str::<Value>(&raw) else { continue };

        let installed_slug = installed.get("slug").and_then(Value::as_str).unwrap_or_default();
        let protected = installed.get("protected") == Some(&Value::Bool(true))
            || PROTECTED_SLUGS.contains(&installed_slug);
        if protected || installed_slug != slug {
            return Err(PackageError::FolderOwnedByOther {
                folder: name,
                installed_slug: installed_slug.to_string(),
                slug: slug.to_string(),
            });
        }
    }
    Ok(())
}

/// Converts a slug like "dnote" into StudlyCase ("Dnote").
pub fn slug_to_studly(slug: &str) -> String {
    let mut result = String::new();
    let mut cap_next = true;
    for c in slug.chars() {
        if c == '-' || c == '_' {
            cap_next = true;
        } else if cap_next {
            result.extend(c.to_uppercase());
            cap_next = false;
        } else {
            result.push(c);
        }
    }
    result
}

/// Installation result report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallReport {
    pub ok: bool,
    pub slug: String,
    pub name: String,
    pub version: String,
    pub folder_name: String,
    pub package_type: String,
    pub was_upgrade: bool,
    pub permissions: Vec<PermissionItem>,
}

/// Uninstallation result report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallReport {
    pub ok: bool,
    pub slug: String,
    pub folder_name: String,
    pub package_type: String,
    pub data_purged: bool,
}

/// Installer configuration options.
#[derive(Debug)]
pub struct InstallOptions<'a> {
    pub force: bool,
    pub consent_granted: bool,
    pub kernel_version: &'a str,
    /// Per-package data root (`{data_dir}/packages`), the same directory the host opens at load time.
    pub packages_dir: &'a Path,
    pub event_bus: Option<&'a Arc<EventBus>>,
}

/// An installed package located by slug.
#[derive(Debug, Clone)]
pub struct InstalledPackage {
    pub dir: PathBuf,
    pub folder_name: String,
    /// `"plugin"` or `"widget"`.
    pub package_type: &'static str,
    pub manifest: Value,
}

/// Package installer engine handling inspection, atomic installation, migrations, rollback, and uninstallation.
#[derive(Debug, Default)]
pub struct PackageInstaller;

impl PackageInstaller {
    /// Inspect an archive file and check its permissions against any existing installation.
    pub fn inspect(
        archive_path: &Path,
        roots: PackageRoots<'_>,
        kernel_version: &str,
    ) -> Result<(PackageArchive, PermissionDiff), PackageError> {
        let archive = PackageArchive::open(archive_path)?;
        archive.verify_compat(kernel_version)?;
        archive.verify_sdk(crate::sdk::SDK_VERSION)?;
        archive.verify_wit()?;

        // Look for existing package manifest to diff permissions
        let installed = Self::find_installed_manifest(roots, &archive.slug);
        let installed_perms = installed.as_ref().map(host_permissions).transpose()?;
        let installed_grants = installed.as_ref().map(crate::sdk::granted);
        let diff = PermissionDiff::diff(installed_perms.as_ref(), &archive.permissions)
            .with_capabilities(installed_grants.as_ref(), &archive.capabilities);

        Ok((archive, diff))
    }

    /// Finds installed permissions if the package is already present in any root's plugins/ or widgets/.
    pub fn find_installed_permissions(
        roots: PackageRoots<'_>,
        slug: &str,
    ) -> Option<PackagePermissions> {
        Self::find_installed_manifest(roots, slug).and_then(|m| host_permissions(&m).ok())
    }

    /// Finds the manifest of an installed package with this slug in any root's plugins/ or widgets/.
    pub fn find_installed_manifest(roots: PackageRoots<'_>, slug: &str) -> Option<Value> {
        Self::find_installed(roots, slug).map(|found| found.manifest)
    }

    /// Locates the package with this slug, bundle root first.
    pub fn find_installed(roots: PackageRoots<'_>, slug: &str) -> Option<InstalledPackage> {
        roots.roots().find_map(|root| {
            PACKAGE_KINDS.iter().find_map(|kind| {
                let entries = std::fs::read_dir(root.join(kind)).ok()?;
                entries.flatten().find_map(|entry| {
                    let content = std::fs::read_to_string(entry.path().join("manifest.json")).ok()?;
                    let manifest = serde_json::from_str::<Value>(&content).ok()?;
                    (manifest.get("slug").and_then(Value::as_str) == Some(slug)).then(|| InstalledPackage {
                        dir: entry.path(),
                        folder_name: entry.file_name().to_string_lossy().into_owned(),
                        package_type: if *kind == "widgets" { "widget" } else { "plugin" },
                        manifest,
                    })
                })
            })
        })
    }

    /// Atomically installs a package from a `.dlpkg` archive into the writable install root.
    pub async fn install(
        archive_path: &Path,
        roots: PackageRoots<'_>,
        opts: InstallOptions<'_>,
    ) -> Result<InstallReport, PackageError> {
        let (archive, diff) = Self::inspect(archive_path, roots, opts.kernel_version)?;

        if Self::find_installed(roots, &archive.slug).is_some_and(|found| roots.is_builtin(&found.dir, &found.manifest)) {
            return Err(PackageError::BuiltinPackage(archive.slug));
        }

        if diff.has_new_permissions && !opts.consent_granted && !opts.force {
            return Err(PackageError::ConsentRequired(diff));
        }

        let target_base = if archive.is_widget {
            roots.installed.join("widgets")
        } else {
            roots.installed.join("plugins")
        };

        if !target_base.exists() {
            std::fs::create_dir_all(&target_base)?;
        }

        // `backend` is the legacy folder name, but Rust manifests may hold the wasm path there.
        let is_folder_name = |value: &str| !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        let folder_name = [archive.backend.as_deref(), Some(archive.name.as_str())]
            .into_iter()
            .flatten()
            .find(|candidate| is_folder_name(candidate))
            .map(str::to_string)
            .unwrap_or_else(|| slug_to_studly(&archive.slug));
        let target_dir = target_base.join(&folder_name);
        // Folder names fold case and `-`/`_`, so `d-market` maps onto `DMarket`; --force may replace the same
        // package, never another one or a protected one.
        assert_target_belongs_to_slug(&target_base, &folder_name, &archive.slug)?;
        let was_upgrade = target_dir.exists();

        // 1. Unpack to staging directory
        let staging_id = Uuid::new_v4();
        let staging_dir = target_base.join(format!(".staging-{}-{}", archive.slug, staging_id));
        std::fs::create_dir_all(&staging_dir)?;

        let mut zip_file = File::open(archive_path)?;
        let mut zip = ZipArchive::new(&mut zip_file)?;

        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let entry_name = entry.name()?.to_string();
            let enclosed = match entry.enclosed_name() {
                Some(p) => p.to_path_buf(),
                None => {
                    let _ = std::fs::remove_dir_all(&staging_dir);
                    return Err(PackageError::PathTraversal(format!(
                        "Invalid path in archive: {entry_name}"
                    )));
                }
            };

            let outpath = staging_dir.join(enclosed);
            if entry_name.ends_with('/') {
                std::fs::create_dir_all(&outpath)?;
            } else {
                if let Some(parent) = outpath.parent()
                    && !parent.exists()
                {
                    std::fs::create_dir_all(parent)?;
                }
                let mut outfile = File::create(&outpath)?;
                std::io::copy(&mut entry, &mut outfile)?;
            }
        }

        // 2. Backup existing version if present
        let backup_dir = if was_upgrade {
            let b_dir = target_base.join(format!(".backup-{}-{}", archive.slug, Uuid::new_v4()));
            if let Err(e) = std::fs::rename(&target_dir, &b_dir) {
                let _ = std::fs::remove_dir_all(&staging_dir);
                return Err(PackageError::Io(e));
            }
            Some(b_dir)
        } else {
            None
        };

        // 3. Move staging to target
        if let Err(e) = std::fs::rename(&staging_dir, &target_dir) {
            // Restore backup if rename fails
            if let Some(ref b) = backup_dir {
                let _ = std::fs::rename(b, &target_dir);
            }
            let _ = std::fs::remove_dir_all(&staging_dir);
            return Err(PackageError::Io(e));
        }

        // 4. Run database migrations if present
        let migrations_dir = target_dir.join("server").join("migrations");
        let data_dir = opts.packages_dir.join(&archive.slug);

        if migrations_dir.is_dir()
            && let Err(e) = Self::run_migrations(&migrations_dir, &data_dir).await
        {
            // Rollback: delete target_dir, restore backup_dir
            let _ = std::fs::remove_dir_all(&target_dir);
            if let Some(ref b) = backup_dir {
                let _ = std::fs::rename(b, &target_dir);
            }
            return Err(e);
        }

        // 5. Success: delete backup directory
        if let Some(ref b) = backup_dir {
            let _ = std::fs::remove_dir_all(b);
        }

        // 6. Dispatch PluginChanged event if event bus is active
        if let Some(bus) = opts.event_bus {
            let action = if was_upgrade { "updated" } else { "installed" };
            bus.publish(PluginChanged {
                plugin_id: archive.slug.clone(),
                action: action.to_string(),
            })
            .await;
        }

        Ok(InstallReport {
            ok: true,
            slug: archive.slug,
            name: archive.name,
            version: archive.version,
            folder_name,
            package_type: if archive.is_widget {
                "widget".to_string()
            } else {
                "plugin".to_string()
            },
            was_upgrade,
            permissions: diff.all_permissions,
        })
    }

    /// Applies `server/migrations/*.sql` with the same tracker the host uses at load time.
    async fn run_migrations(migrations_dir: &Path, data_dir: &Path) -> Result<(), PackageError> {
        std::fs::create_dir_all(data_dir)?;
        let connect_opts = SqliteConnectOptions::new()
            .filename(data_dir.join("data.sqlite"))
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(connect_opts)
            .await?;
        let result = crate::capabilities::db::run_migrations(&pool, migrations_dir).await;
        pool.close().await;
        result.map(|_| ()).map_err(PackageError::MigrationFailed)
    }

    /// Uninstalls an installed package; built-ins (shipped or `protected`) are refused.
    pub async fn uninstall(
        slug: &str,
        roots: PackageRoots<'_>,
        packages_dir: &Path,
        purge: bool,
        event_bus: Option<&Arc<EventBus>>,
    ) -> Result<UninstallReport, PackageError> {
        if PROTECTED_SLUGS.contains(&slug) {
            return Err(PackageError::ProtectedPackage(slug.to_string()));
        }

        let InstalledPackage { dir, folder_name, package_type, manifest } =
            Self::find_installed(roots, slug).ok_or_else(|| PackageError::NotFound(slug.to_string()))?;
        if roots.is_builtin(&dir, &manifest) {
            return Err(PackageError::ProtectedPackage(slug.to_string()));
        }

        // 1. Purge data if requested
        let data_dir = packages_dir.join(slug);
        let mut data_purged = false;
        if purge && data_dir.exists() {
            std::fs::remove_dir_all(&data_dir)?;
            data_purged = true;
        }

        // 2. Remove package directory
        std::fs::remove_dir_all(&dir)?;

        // 3. Dispatch PluginChanged event
        if let Some(bus) = event_bus {
            bus.publish(PluginChanged {
                plugin_id: slug.to_string(),
                action: "uninstalled".to_string(),
            })
            .await;
        }

        Ok(UninstallReport {
            ok: true,
            slug: slug.to_string(),
            folder_name,
            package_type: package_type.to_string(),
            data_purged,
        })
    }

    /// Packs a package folder into a release `.dlpkg` archive.
    pub fn pack(package_dir: &Path, out_dir: &Path) -> Result<PathBuf, PackageError> {
        let manifest_path = package_dir.join("manifest.json");
        if !manifest_path.is_file() {
            return Err(PackageError::InvalidPackage(format!(
                "manifest.json missing in {}",
                package_dir.display()
            )));
        }

        let content = std::fs::read_to_string(&manifest_path)?;
        let manifest: Value = serde_json::from_str(&content)?;
        let slug = manifest
            .get("slug")
            .and_then(Value::as_str)
            .ok_or_else(|| PackageError::InvalidPackage("Missing 'slug'".to_string()))?;
        let version = manifest
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("0.1.0");

        validate_prebuilt_frontend(&manifest, |rel| package_dir.join(rel).is_file())?;

        if !out_dir.exists() {
            std::fs::create_dir_all(out_dir)?;
        }

        let out_file_name = format!("{slug}-{version}.dlpkg");
        let out_path = out_dir.join(&out_file_name);

        let file = File::create(&out_path)?;
        let mut zip = ZipWriter::new(file);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        Self::add_file_to_zip(&mut zip, &manifest_path, "manifest.json", options)?;

        let readme_path = package_dir.join("README.md");
        if readme_path.is_file() {
            Self::add_file_to_zip(&mut zip, &readme_path, "README.md", options)?;
        }

        let wasm_path = package_dir.join("server").join("backend.wasm");
        if wasm_path.is_file() {
            Self::add_file_to_zip(&mut zip, &wasm_path, "server/backend.wasm", options)?;
        }

        for sub in &["server/migrations", "frontend", "lang", "docs", "sidecar"] {
            let sub_path = package_dir.join(sub);
            if sub_path.is_dir() {
                Self::add_dir_to_zip(&mut zip, &sub_path, sub, options)?;
            }
        }

        zip.finish()?;
        Ok(out_path)
    }

    /// Builds `frontend/dist` for a package when it ships frontend sources without prebuilt output.
    ///
    /// Returns `Ok(true)` if a build ran, or `Ok(false)` if the package is headless or already has `frontend/dist`.
    pub fn build_frontend_if_missing(
        package_dir: &Path,
        workspace_hint: Option<&Path>,
    ) -> Result<bool, PackageError> {
        let manifest_path = package_dir.join("manifest.json");
        if !manifest_path.is_file() {
            return Err(PackageError::InvalidPackage(format!(
                "manifest.json missing in {}",
                package_dir.display()
            )));
        }
        let manifest: Value = serde_json::from_str(&std::fs::read_to_string(&manifest_path)?)?;
        if validate_prebuilt_frontend(&manifest, |rel| package_dir.join(rel).is_file()).is_ok() {
            return Ok(false);
        }

        let cwd = std::env::current_dir().ok();
        let script = workspace_hint
            .into_iter()
            .flat_map(|p| p.ancestors())
            .chain(package_dir.ancestors())
            .chain(cwd.as_deref().into_iter().flat_map(|p| p.ancestors()))
            .map(|dir| dir.join("scripts/build-package-frontend.mjs"))
            .find(|candidate| candidate.is_file())
            .ok_or_else(|| {
                PackageError::InvalidPackage(
                    "Package has unbuilt frontend source and scripts/build-package-frontend.mjs was not found.".into(),
                )
            })?;

        let status = std::process::Command::new("node")
            .arg(&script)
            .arg(package_dir)
            .status()
            .map_err(|e| PackageError::InvalidPackage(format!("Failed to launch node for frontend build: {e}")))?;

        if !status.success() {
            return Err(PackageError::InvalidPackage(format!(
                "Package frontend build failed for {} with status {status}",
                package_dir.display()
            )));
        }
        Ok(true)
    }

    fn add_file_to_zip<W: Write + std::io::Seek>(
        zip: &mut ZipWriter<W>,
        file_path: &Path,
        zip_name: &str,
        options: SimpleFileOptions,
    ) -> Result<(), PackageError> {
        let data = std::fs::read(file_path)?;
        zip.start_file(zip_name, options)?;
        zip.write_all(&data)?;
        Ok(())
    }

    fn add_dir_to_zip<W: Write + std::io::Seek>(
        zip: &mut ZipWriter<W>,
        dir_path: &Path,
        base_zip_name: &str,
        options: SimpleFileOptions,
    ) -> Result<(), PackageError> {
        let entries = match std::fs::read_dir(dir_path) {
            Ok(e) => e,
            Err(_) => return Ok(()),
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();

            if name == ".git" || name == "node_modules" || name == ".DS_Store" {
                continue;
            }

            let entry_zip_name = format!("{base_zip_name}/{name}");
            if path.is_dir() {
                Self::add_dir_to_zip(zip, &path, &entry_zip_name, options)?;
            } else if path.is_file() {
                Self::add_file_to_zip(zip, &path, &entry_zip_name, options)?;
            }
        }

        Ok(())
    }
}
