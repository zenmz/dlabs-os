//! Legacy DLabsOS Importer
//!
//! Handles first-launch and CLI migration from a legacy Laravel/PHP installation:
//! - Validates legacy data layout (.env, database/database.sqlite); the PHP code itself may already be gone
//! - Reads .env and securely provisions config.toml and credentials
//! - Splits monolithic database.sqlite into core.sqlite and per-package databases
//! - Copies P2P endpoint identity, contacts, and daemon states
//! - Copies KeyVault and DVault files without re-encryption
//! - Copies package storage files (storage/app/{slug})
//! - Performs post-import verification self-check

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use dlabs_crypt::Encrypter;
use dlabs_db::{is_migrated, split_legacy_database, DbPool};

/// Errors encountered during migration from legacy installation.
#[derive(Debug, Error)]
pub enum ImporterError {
    #[error("Source installation validation failed: {0}")]
    Validation(String),

    #[error("I/O error during import: {0}")]
    Io(#[from] std::io::Error),

    #[error("Database error during import: {0}")]
    Db(#[from] dlabs_db::DbError),

    #[error("Crypto error during import: {0}")]
    Crypto(String),

    #[error("Verification self-check failed: {0}")]
    VerificationFailed(String),

    #[error("General import error: {0}")]
    General(String),
}

/// Options configuring the import process.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOptions {
    /// Path to the legacy DLabsOS root repository.
    pub source_path: PathBuf,
    /// Destination root data directory (e.g. data_dir/storage).
    pub target_data_dir: PathBuf,
    /// If true, analyze and validate without copying files or creating databases.
    pub dry_run: bool,
    /// Skip post-migration verification self-check.
    pub skip_verify: bool,
    /// Whether to signal legacy processes to terminate after successful migration.
    pub stop_legacy_processes: bool,
}

/// Summary of all assets imported and verified.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportSummary {
    pub source_path: PathBuf,
    pub target_data_dir: PathBuf,
    pub env_keys_imported: Vec<String>,
    pub core_tables_migrated: HashMap<String, i64>,
    pub dropped_framework_tables: Vec<String>,
    pub packages_migrated: Vec<String>,
    pub p2p_state_copied: bool,
    pub vault_copied: bool,
    pub files_copied: u64,
    pub verification_passed: bool,
    pub errors: Vec<String>,
}

/// Validates whether the given directory contains a valid legacy DLabsOS installation.
pub fn validate_source(path: &Path) -> Result<(), ImporterError> {
    if !path.is_dir() {
        return Err(ImporterError::Validation(format!(
            "Source path '{}' is not a directory",
            path.display()
        )));
    }

    let env_file = path.join(".env");
    if !env_file.is_file() {
        return Err(ImporterError::Validation(format!(
            "Missing .env file in '{}'",
            path.display()
        )));
    }

    let db_file = path.join("database").join("database.sqlite");
    if !db_file.is_file() {
        return Err(ImporterError::Validation(format!(
            "Missing database/database.sqlite in '{}'",
            path.display()
        )));
    }

    Ok(())
}

/// Parses key=value pairs from a .env file.
pub fn parse_env_file(path: &Path) -> Result<HashMap<String, String>, std::io::Error> {
    let content = std::fs::read_to_string(path)?;
    let mut map = HashMap::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim().to_string();
            let mut val = v.trim().to_string();
            if val.len() >= 2
                && ((val.starts_with('"') && val.ends_with('"'))
                    || (val.starts_with('\'') && val.ends_with('\'')))
            {
                val = val[1..val.len() - 1].to_string();
            }
            map.insert(key, val);
        }
    }

    Ok(map)
}

/// Recursively copies a directory tree, creating destination directories as needed.
pub fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<u64> {
    if !src.exists() {
        return Ok(0);
    }

    std::fs::create_dir_all(dst)?;
    let mut count = 0;

    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let from = entry.path();
        let to = dst.join(entry.file_name());

        if ty.is_dir() {
            count += copy_dir_all(&from, &to)?;
        } else if ty.is_file() {
            std::fs::copy(&from, &to)?;
            count += 1;
        }
    }

    Ok(count)
}

/// Executes the full migration pipeline from legacy install to native DLabsOS structure.
pub async fn run_import(options: &ImportOptions) -> Result<ImportSummary, ImporterError> {
    // 1. Validate source
    validate_source(&options.source_path)?;

    let mut summary = ImportSummary {
        source_path: options.source_path.clone(),
        target_data_dir: options.target_data_dir.clone(),
        ..Default::default()
    };

    if options.dry_run {
        tracing::info!("Dry run: source installation validated successfully.");
        return Ok(summary);
    }

    std::fs::create_dir_all(&options.target_data_dir)?;
    let storage_dir = options.target_data_dir.join("storage");
    std::fs::create_dir_all(&storage_dir)?;

    // 2. Read and migrate .env configuration and credentials
    let env_path = options.source_path.join(".env");
    let env_vars = parse_env_file(&env_path)?;

    // Legacy values win over anything generated earlier: existing encrypted rows need the legacy APP_KEY.
    let mut node_config = dlabs_config::Config::for_data_dir(options.target_data_dir.clone());
    if let Ok(loaded) = dlabs_config::Config::load(None, Some(&node_config.config_file_path())) {
        node_config.secrets = loaded.secrets;
        node_config.realtime = loaded.realtime;
    }
    let mut import = |key: &str, target: &mut String| {
        if let Some(val) = env_vars.get(key).filter(|v| !v.is_empty()) {
            summary.env_keys_imported.push(key.to_string());
            *target = val.clone();
        }
    };
    let secrets = &mut node_config.secrets;
    for (key, slot) in [
        ("APP_KEY", &mut secrets.app_key),
        ("APP_PREVIOUS_KEYS", &mut secrets.app_previous_keys),
        ("AICHAT_MCP_TOKEN", &mut secrets.mcp_token),
        ("P2P_TURN_SECRET", &mut secrets.p2p_turn_secret),
        ("UNSPLASH_ACCESS_KEY", &mut secrets.unsplash_access_key),
    ] {
        let mut value = slot.clone().unwrap_or_default();
        import(key, &mut value);
        if !value.is_empty() {
            *slot = Some(value);
        }
    }
    let realtime = &mut node_config.realtime;
    import("REVERB_APP_ID", &mut realtime.app_id);
    import("REVERB_APP_KEY", &mut realtime.app_key);
    import("REVERB_APP_SECRET", &mut realtime.app_secret);
    node_config
        .persist_secrets()
        .map_err(|e| ImporterError::Validation(format!("Failed to write config.toml: {e}")))?;
    summary.files_copied += 1;

    // 3. Database split: database.sqlite -> core.sqlite + per-package databases
    let legacy_db = options.source_path.join("database").join("database.sqlite");
    let split_report = split_legacy_database(&legacy_db, &options.target_data_dir).await?;
    for package in split_report.packages.keys() {
        let package_dir = options.target_data_dir.join("packages").join(package);
        std::fs::rename(package_dir.join("db.sqlite"), package_dir.join("data.sqlite"))?;
    }
    summary.core_tables_migrated = split_report.core_tables;
    summary.dropped_framework_tables = split_report.dropped_framework_tables;
    summary.packages_migrated = split_report.packages.keys().cloned().collect();

    // 4. Copy P2P daemon identity and state
    let src_p2p = options.source_path.join("storage").join("daemons").join("p2p");
    let dst_p2p = options.target_data_dir.join("p2p");
    if src_p2p.is_dir() {
        let copied = copy_dir_all(&src_p2p, &dst_p2p)?;
        summary.files_copied += copied;
        summary.p2p_state_copied = true;
    }

    // 5. Copy key custody files (KeyVault / DVault)
    let src_vault = options.source_path.join("storage").join("dvault");
    let dst_vault = storage_dir.join("dvault");
    if src_vault.is_dir() {
        let copied = copy_dir_all(&src_vault, &dst_vault)?;
        summary.files_copied += copied;
        summary.vault_copied = true;
    }

    // 6. Copy package application storage files (storage/app/{slug} -> storage/packages/{slug}/files)
    let src_app_storage = options.source_path.join("storage").join("app");
    if src_app_storage.is_dir() {
        for entry in std::fs::read_dir(&src_app_storage)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let slug = entry.file_name();
                let dst_pkg_files = options.target_data_dir.join("packages").join(&slug).join("files");
                let copied = copy_dir_all(&entry.path(), &dst_pkg_files)?;
                summary.files_copied += copied;
            }
        }
    }

    // 7. Verification self-check
    if !options.skip_verify {
        verify_import(&summary, &env_vars).await?;
        summary.verification_passed = true;
    }

    Ok(summary)
}

/// Verifies that imported databases and credentials function correctly.
pub async fn verify_import(
    summary: &ImportSummary,
    env_vars: &HashMap<String, String>,
) -> Result<(), ImporterError> {
    // 1. Verify core.sqlite exists and is fully migrated
    let core_db_path = summary.target_data_dir.join("core.sqlite");
    if !core_db_path.is_file() {
        return Err(ImporterError::VerificationFailed(
            "core.sqlite was not generated".to_string(),
        ));
    }

    let core_pool = DbPool::connect(&core_db_path).await?;
    if !is_migrated(&core_pool).await? {
        return Err(ImporterError::VerificationFailed(
            "core.sqlite does not have baseline migrations applied".to_string(),
        ));
    }

    // 2. Verify APP_KEY validity
    if let Some(app_key) = env_vars.get("APP_KEY") {
        let encrypter = Encrypter::from_env(app_key, None)
            .map_err(|e| ImporterError::Crypto(format!("Invalid imported APP_KEY: {e}")))?;
        
        let test_plaintext = "dlabsos_verification_probe_token";
        let encrypted = encrypter
            .encrypt_string(test_plaintext)
            .map_err(|e| ImporterError::Crypto(format!("Probe encryption failed: {e}")))?;
        let decrypted = encrypter
            .decrypt_string(&encrypted)
            .map_err(|e| ImporterError::Crypto(format!("Probe decryption failed: {e}")))?;

        if decrypted != test_plaintext {
            return Err(ImporterError::VerificationFailed(
                "Decrypted probe payload did not match plaintext".to_string(),
            ));
        }
    }

    Ok(())
}
