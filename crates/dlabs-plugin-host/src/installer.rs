//! Package archive (.dlpkg) reader, verifier, atomic installer, and packager.

use crate::permissions::{FileAccess, PackagePermissions, ProcessArgs};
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

/// Current default kernel version string for compatibility checks.
pub const CURRENT_KERNEL_VERSION: &str = "1.3.0";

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

    #[error("WIT compatibility failure: {0}")]
    WitIncompatible(String),

    #[error("Signature verification failure: {0}")]
    SignatureInvalid(String),

    #[error("Package consent required for new permissions")]
    ConsentRequired(PermissionDiff),

    #[error("Package '{0}' is protected and cannot be uninstalled")]
    ProtectedPackage(String),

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

        // 3. HTTP network
        for host in &requested.http {
            let item = PermissionItem {
                category: "http".to_string(),
                title: format!("Outbound HTTP network: {host}"),
                detail: format!("Connect to network host {host}"),
                danger: "medium".to_string(),
            };
            all_permissions.push(item.clone());

            let is_new = match installed {
                None => true,
                Some(inst) => !inst.http.contains(host) && !inst.http.contains("*"),
            };
            if is_new {
                new_permissions.push(item);
            }
        }

        // 4. P2P networking
        if requested.p2p {
            let item = PermissionItem {
                category: "p2p".to_string(),
                title: "Peer-to-peer networking".to_string(),
                detail: "Participate in P2P mesh and send/receive mailbox messages".to_string(),
                danger: "medium".to_string(),
            };
            all_permissions.push(item.clone());
            if installed.map(|i| !i.p2p).unwrap_or(true) {
                new_permissions.push(item);
            }
        }

        // 5. Database access
        if requested.db {
            let item = PermissionItem {
                category: "database".to_string(),
                title: "Package database".to_string(),
                detail: "Create and query package SQLite database".to_string(),
                danger: "standard".to_string(),
            };
            all_permissions.push(item.clone());
            if installed.map(|i| !i.db).unwrap_or(true) {
                new_permissions.push(item);
            }
        }

        // 6. Secrets access
        for sec in &requested.secrets {
            let item = PermissionItem {
                category: "secrets".to_string(),
                title: format!("Key vault: {sec}"),
                detail: format!("Access key vault to {sec} data"),
                danger: "high".to_string(),
            };
            all_permissions.push(item.clone());
            let is_new = match installed {
                None => true,
                Some(inst) => !inst.secrets.contains(sec),
            };
            if is_new {
                new_permissions.push(item);
            }
        }

        // 7. Core access
        if requested.core {
            let item = PermissionItem {
                category: "core".to_string(),
                title: "Access core services".to_string(),
                detail: "Read workspace projects and settings".to_string(),
                danger: "standard".to_string(),
            };
            all_permissions.push(item.clone());
            if installed.map(|i| !i.core).unwrap_or(true) {
                new_permissions.push(item);
            }
        }

        PermissionDiff {
            has_new_permissions: !new_permissions.is_empty(),
            new_permissions,
            all_permissions,
        }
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
            .and_then(|s| s.get("widget"))
            .is_some()
            || manifest
                .get("category")
                .and_then(Value::as_str)
                .map(|c| c == "widget")
                .unwrap_or(false);

        let permissions = if let Some(perms_val) = manifest.get("permissions") {
            serde_json::from_value(perms_val.clone()).unwrap_or_default()
        } else {
            PackagePermissions::default()
        };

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

/// Compares version numbers like "1.3.0" vs "1.2.0".
pub fn compare_version(v1: &str, v2: &str) -> std::cmp::Ordering {
    let p1: Vec<u64> = v1.split('.').filter_map(|s| s.parse().ok()).collect();
    let p2: Vec<u64> = v2.split('.').filter_map(|s| s.parse().ok()).collect();
    p1.cmp(&p2)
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
    pub event_bus: Option<&'a Arc<EventBus>>,
}

/// Package installer engine handling inspection, atomic installation, migrations, rollback, and uninstallation.
#[derive(Debug, Default)]
pub struct PackageInstaller;

impl PackageInstaller {
    /// Inspect an archive file and check its permissions against any existing installation.
    pub fn inspect(
        archive_path: &Path,
        workspace_root: &Path,
        kernel_version: &str,
    ) -> Result<(PackageArchive, PermissionDiff), PackageError> {
        let archive = PackageArchive::open(archive_path)?;
        archive.verify_compat(kernel_version)?;
        archive.verify_wit()?;

        // Look for existing package manifest to diff permissions
        let installed_perms = Self::find_installed_permissions(workspace_root, &archive.slug);
        let diff = PermissionDiff::diff(installed_perms.as_ref(), &archive.permissions);

        Ok((archive, diff))
    }

    /// Finds installed permissions if the package is already present in plugins/ or widgets/.
    pub fn find_installed_permissions(
        workspace_root: &Path,
        slug: &str,
    ) -> Option<PackagePermissions> {
        for base in &["plugins", "widgets"] {
            let base_dir = workspace_root.join(base);
            if let Ok(entries) = std::fs::read_dir(base_dir) {
                for entry in entries.flatten() {
                    let manifest_file = entry.path().join("manifest.json");
                    if manifest_file.is_file()
                        && let Ok(content) = std::fs::read_to_string(&manifest_file)
                        && let Ok(val) = serde_json::from_str::<Value>(&content)
                        && val.get("slug").and_then(Value::as_str) == Some(slug)
                    {
                        if let Some(perms_val) = val.get("permissions") {
                            return serde_json::from_value(perms_val.clone()).ok();
                        }
                        return Some(PackagePermissions::default());
                    }
                }
            }
        }
        None
    }

    /// Atomically installs a package from a `.dlpkg` archive into the workspace.
    pub async fn install(
        archive_path: &Path,
        workspace_root: &Path,
        opts: InstallOptions<'_>,
    ) -> Result<InstallReport, PackageError> {
        let (archive, diff) = Self::inspect(archive_path, workspace_root, opts.kernel_version)?;

        if diff.has_new_permissions && !opts.consent_granted && !opts.force {
            return Err(PackageError::ConsentRequired(diff));
        }

        let target_base = if archive.is_widget {
            workspace_root.join("widgets")
        } else {
            workspace_root.join("plugins")
        };

        if !target_base.exists() {
            std::fs::create_dir_all(&target_base)?;
        }

        let folder_name = archive
            .backend
            .clone()
            .unwrap_or_else(|| slug_to_studly(&archive.slug));
        let target_dir = target_base.join(&folder_name);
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
        let data_dir = workspace_root.join("packages").join(&archive.slug);

        if migrations_dir.is_dir()
            && let Err(e) = Self::run_migrations(&migrations_dir, &data_dir).await
        {
            // Rollback: delete target_dir, restore backup_dir
            let _ = std::fs::remove_dir_all(&target_dir);
            if let Some(ref b) = backup_dir {
                let _ = std::fs::rename(b, &target_dir);
            }
            return Err(PackageError::MigrationFailed(e.to_string()));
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

    /// Executes SQL migrations inside `server/migrations/*.sql` on the package SQLite DB.
    async fn run_migrations(migrations_dir: &Path, data_dir: &Path) -> Result<(), PackageError> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("data.sqlite");
        let connect_opts = SqliteConnectOptions::new()
            .filename(&db_path)
            .create_if_missing(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(connect_opts)
            .await?;

        // Initialize migrations tracking table
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS _migrations (
                id TEXT PRIMARY KEY,
                applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&pool)
        .await?;

        let mut migration_files: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(migrations_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && path.extension().map(|e| e == "sql").unwrap_or(false) {
                    migration_files.push(path);
                }
            }
        }

        migration_files.sort();

        for file in migration_files {
            let filename = file
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();

            let row = sqlx::query_scalar::<_, i64>("SELECT COUNT(1) FROM _migrations WHERE id = ?")
                .bind(&filename)
                .fetch_one(&pool)
                .await?;

            if row == 0 {
                let sql = std::fs::read_to_string(&file)?;
                let mut tx = pool.begin().await?;

                // Execute SQL statements in migration
                for statement in sql.split(';') {
                    let trimmed = statement.trim();
                    if !trimmed.is_empty() {
                        sqlx::query(trimmed).execute(&mut *tx).await?;
                    }
                }

                sqlx::query("INSERT INTO _migrations (id) VALUES (?)")
                    .bind(&filename)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;
            }
        }

        pool.close().await;
        Ok(())
    }

    /// Uninstalls an installed package from the workspace.
    pub async fn uninstall(
        slug: &str,
        workspace_root: &Path,
        purge: bool,
        event_bus: Option<&Arc<EventBus>>,
    ) -> Result<UninstallReport, PackageError> {
        if PROTECTED_SLUGS.contains(&slug) {
            return Err(PackageError::ProtectedPackage(slug.to_string()));
        }

        let mut target_dir: Option<(PathBuf, String, String)> = None;

        for base in &["plugins", "widgets"] {
            let base_dir = workspace_root.join(base);
            if let Ok(entries) = std::fs::read_dir(&base_dir) {
                for entry in entries.flatten() {
                    let manifest_file = entry.path().join("manifest.json");
                    if manifest_file.is_file()
                        && let Ok(content) = std::fs::read_to_string(&manifest_file)
                        && let Ok(val) = serde_json::from_str::<Value>(&content)
                        && val.get("slug").and_then(Value::as_str) == Some(slug)
                    {
                        let folder = entry.file_name().to_string_lossy().to_string();
                        let pkg_type = if *base == "widgets" {
                            "widget".to_string()
                        } else {
                            "plugin".to_string()
                        };
                        target_dir = Some((entry.path(), folder, pkg_type));
                        break;
                    }
                }
            }
            if target_dir.is_some() {
                break;
            }
        }

        let (dir, folder_name, package_type) =
            target_dir.ok_or_else(|| PackageError::NotFound(slug.to_string()))?;

        // 1. Purge data if requested
        let data_dir = workspace_root.join("packages").join(slug);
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
            package_type,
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
