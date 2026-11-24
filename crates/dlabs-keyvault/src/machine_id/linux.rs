use super::MachineIdAdapter;
use crate::error::KeyVaultError;
use std::fs;
use std::path::{Path, PathBuf};

/// Reads `/etc/machine-id` directly matching `App\KeyVault\MachineId\LinuxMachineId`.
#[derive(Debug)]
pub struct LinuxMachineId {
    path: PathBuf,
}

impl Default for LinuxMachineId {
    fn default() -> Self {
        Self {
            path: PathBuf::from("/etc/machine-id"),
        }
    }
}

impl LinuxMachineId {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl MachineIdAdapter for LinuxMachineId {
    fn platform_namespace(&self) -> &str {
        "linux"
    }

    fn current(&self) -> Result<String, KeyVaultError> {
        let path = if self.path.exists() {
            &self.path
        } else if Path::new("/var/lib/dbus/machine-id").exists() {
            Path::new("/var/lib/dbus/machine-id")
        } else {
            &self.path
        };

        let contents = fs::read_to_string(path).map_err(|e| {
            KeyVaultError::Vault(format!("Failed to read machine-id from {:?}: {}", path, e))
        })?;

        let trimmed = contents.trim();
        if trimmed.is_empty() {
            return Err(KeyVaultError::Vault(format!(
                "machine-id file {:?} is empty",
                path
            )));
        }

        Ok(trimmed.to_string())
    }
}
