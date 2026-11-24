use super::MachineIdAdapter;
use crate::error::KeyVaultError;
use std::process::Command;

/// `IOPlatformUUID` via `ioreg` matching `App\KeyVault\MachineId\MacOsMachineId`.
#[derive(Debug, Default)]
pub struct MacOsMachineId;

impl MachineIdAdapter for MacOsMachineId {
    fn platform_namespace(&self) -> &str {
        "darwin"
    }

    fn current(&self) -> Result<String, KeyVaultError> {
        let output = Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .map_err(|e| KeyVaultError::Vault(format!("Failed to run `ioreg`: {}", e)))?;

        if !output.status.success() {
            return Err(KeyVaultError::Vault(
                "ioreg exited with non-zero status".to_string(),
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_uuid(&stdout)
    }
}

impl MacOsMachineId {
    pub fn parse_uuid(output: &str) -> Result<String, KeyVaultError> {
        for line in output.lines() {
            if line.contains("\"IOPlatformUUID\"")
                && let Some(start) = line.find('=')
            {
                let val = line[start + 1..].trim().trim_matches('"');
                if !val.is_empty() {
                    return Ok(val.to_string());
                }
            }
        }
        Err(KeyVaultError::Vault(
            "IOPlatformUUID not found in `ioreg` output.".to_string(),
        ))
    }
}
