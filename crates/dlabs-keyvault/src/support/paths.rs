use std::path::{Path, PathBuf};

/// On-disk locations for KeyVault envelopes matching `App\KeyVault\Support\KeyVaultPaths`.
pub struct KeyVaultPaths;

impl KeyVaultPaths {
    pub fn envelope(base_storage: &Path, role: &str) -> PathBuf {
        base_storage
            .join("licensing/keys")
            .join(format!("{}.envelope.json", role))
    }

    pub fn attempts(base_storage: &Path, role: &str) -> PathBuf {
        base_storage
            .join("licensing/keys")
            .join(format!("{}.attempts.json", role))
    }

    pub fn root_share(base_storage: &Path, holder: &str) -> PathBuf {
        base_storage
            .join("licensing/root-shares")
            .join(format!("{}.envelope.json", holder))
    }

    pub fn root_share_recovery(base_storage: &Path, holder: &str) -> PathBuf {
        base_storage
            .join("licensing/root-shares")
            .join(format!("{}.recovery.json", holder))
    }

    pub fn backup(base_storage: &Path, role: &str, timestamp: i64) -> PathBuf {
        base_storage
            .join("licensing/backups")
            .join(format!("{}-{}.envelope.json", role, timestamp))
    }
}
