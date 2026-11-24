use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// File access level for scoped filesystem permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileAccess {
    #[serde(rename = "read")]
    Read,
    #[serde(rename = "read-write")]
    ReadWrite,
}

/// Permission for a specific filesystem scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileScopePermission {
    pub scope: String,
    #[serde(default = "default_read_write")]
    pub access: FileAccess,
}

fn default_read_write() -> FileAccess {
    FileAccess::ReadWrite
}

/// Declared and granted permissions for a plugin package.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackagePermissions {
    #[serde(default)]
    pub db: bool,
    #[serde(default)]
    pub kv: bool,
    #[serde(default)]
    pub settings: HashSet<String>,
    #[serde(default = "default_true")]
    pub log: bool,
    #[serde(default = "default_true")]
    pub i18n: bool,
    #[serde(default)]
    pub files: Vec<FileScopePermission>,
    #[serde(default)]
    pub secrets: HashSet<String>,
}

fn default_true() -> bool {
    true
}

impl Default for PackagePermissions {
    fn default() -> Self {
        Self {
            db: false,
            kv: false,
            settings: HashSet::new(),
            log: true,
            i18n: true,
            files: Vec::new(),
            secrets: HashSet::new(),
        }
    }
}

impl PackagePermissions {
    /// Create permissions granting access to all Batch 1 capabilities.
    pub fn allow_all() -> Self {
        let mut settings = HashSet::new();
        settings.insert("*".to_string());
        let mut secrets = HashSet::new();
        secrets.insert("encrypt".to_string());
        secrets.insert("decrypt".to_string());
        Self {
            db: true,
            kv: true,
            settings,
            log: true,
            i18n: true,
            files: vec![
                FileScopePermission {
                    scope: "data".to_string(),
                    access: FileAccess::ReadWrite,
                },
                FileScopePermission {
                    scope: "projects".to_string(),
                    access: FileAccess::ReadWrite,
                },
                FileScopePermission {
                    scope: "home".to_string(),
                    access: FileAccess::ReadWrite,
                },
            ],
            secrets,
        }
    }

    /// Check if database capability is permitted.
    pub fn check_db(&self) -> Result<(), String> {
        if self.db {
            Ok(())
        } else {
            Err("permission-denied: db".to_string())
        }
    }

    /// Check if key-value capability is permitted.
    pub fn check_kv(&self) -> Result<(), String> {
        if self.kv {
            Ok(())
        } else {
            Err("permission-denied: kv".to_string())
        }
    }

    /// Check if reading a settings key is permitted.
    pub fn check_settings(&self, key: &str) -> Result<(), String> {
        if self.settings.contains("*") || self.settings.contains(key) {
            Ok(())
        } else {
            Err("permission-denied: settings".to_string())
        }
    }

    /// Check if logging is permitted.
    pub fn check_log(&self) -> Result<(), String> {
        if self.log {
            Ok(())
        } else {
            Err("permission-denied: log".to_string())
        }
    }

    /// Check if translation is permitted.
    pub fn check_i18n(&self) -> Result<(), String> {
        if self.i18n {
            Ok(())
        } else {
            Err("permission-denied: i18n".to_string())
        }
    }

    /// Check if accessing a filesystem scope is permitted.
    pub fn check_files(&self, scope: &str, require_write: bool) -> Result<(), String> {
        // Scope "data" is the package's private directory and is always granted.
        if scope == "data" {
            return Ok(());
        }

        let permitted = self.files.iter().find(|p| p.scope == scope);
        match permitted {
            Some(perm) => {
                if require_write && perm.access != FileAccess::ReadWrite {
                    Err(format!("permission-denied: files:{scope}"))
                } else {
                    Ok(())
                }
            }
            None => Err(format!("permission-denied: files:{scope}")),
        }
    }

    /// Check if encrypting secrets is permitted.
    pub fn check_secrets_encrypt(&self) -> Result<(), String> {
        if self.secrets.contains("encrypt") || self.secrets.contains("*") {
            Ok(())
        } else {
            Err("permission-denied: secrets:encrypt".to_string())
        }
    }

    /// Check if decrypting secrets is permitted.
    pub fn check_secrets_decrypt(&self) -> Result<(), String> {
        if self.secrets.contains("decrypt") || self.secrets.contains("*") {
            Ok(())
        } else {
            Err("permission-denied: secrets:decrypt".to_string())
        }
    }
}
