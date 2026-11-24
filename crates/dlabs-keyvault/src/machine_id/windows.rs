use super::MachineIdAdapter;
use crate::error::KeyVaultError;
use std::process::Command;

/// `MachineGuid` from `HKLM\SOFTWARE\Microsoft\Cryptography` via `reg query` matching `App\KeyVault\MachineId\WindowsMachineId`.
#[derive(Debug, Default)]
pub struct WindowsMachineId;

impl MachineIdAdapter for WindowsMachineId {
    fn platform_namespace(&self) -> &str {
        "windows"
    }

    fn current(&self) -> Result<String, KeyVaultError> {
        let output = Command::new("reg")
            .args(["query", r"HKLM\SOFTWARE\Microsoft\Cryptography", "/v", "MachineGuid"])
            .output()
            .map_err(|e| KeyVaultError::Vault(format!("Failed to run `reg query`: {}", e)))?;

        if !output.status.success() {
            return Err(KeyVaultError::Vault(
                "reg query exited with non-zero status".to_string(),
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_guid(&stdout)
    }
}

impl WindowsMachineId {
    pub fn parse_guid(output: &str) -> Result<String, KeyVaultError> {
        for line in output.lines() {
            if line.contains("MachineGuid") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 && parts[1] == "REG_SZ" {
                    return Ok(parts[2].to_string());
                }
            }
        }
        Err(KeyVaultError::Vault(
            "MachineGuid not found in `reg query` output.".to_string(),
        ))
    }
}
