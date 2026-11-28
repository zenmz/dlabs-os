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

/// Permitted arguments policy for process execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessArgs {
    #[serde(rename = "any")]
    Any,
    #[serde(untagged)]
    List(Vec<String>),
}

/// Permission for executing an allowlisted process binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessPermission {
    pub program: String,
    #[serde(default = "default_process_args_any")]
    pub args: ProcessArgs,
}

fn default_process_args_any() -> ProcessArgs {
    ProcessArgs::Any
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
    #[serde(default)]
    pub process: Vec<ProcessPermission>,
    #[serde(default)]
    pub http: HashSet<String>,
    #[serde(default)]
    pub realtime: HashSet<String>,
    #[serde(default = "default_true")]
    pub bus: bool,
    #[serde(default)]
    pub p2p: bool,
    #[serde(default = "default_true")]
    pub licensing: bool,
    #[serde(default)]
    pub core: bool,
    #[serde(default)]
    pub packages: HashSet<String>,
    /// Extra P2P mailbox apps (beyond the package slug) whose inbound frames this package receives.
    #[serde(default)]
    pub mailboxes: HashSet<String>,
    /// WebRTC signaling has no app name, so a package opts in explicitly to receive `signal` frames.
    #[serde(default)]
    pub signal: bool,
    /// P2P feed apps whose append-only feed frames this package receives.
    #[serde(default)]
    pub feeds: HashSet<String>,
    /// Core/package bus events delivered to the guest `on-event`; `prefix.*` matches a namespace.
    #[serde(default)]
    pub events: HashSet<String>,
    /// Read the package inventory, pack installed packages and install archives (`packages.*` admin hostcalls).
    #[serde(default)]
    pub manage_packages: bool,
    /// KeyVault roles whose envelope the package may unlock with a user-supplied passphrase (`keyvault.unlock`).
    #[serde(default)]
    pub keyvault: HashSet<String>,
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
            process: Vec::new(),
            http: HashSet::new(),
            realtime: HashSet::new(),
            bus: true,
            p2p: false,
            licensing: true,
            core: false,
            packages: HashSet::new(),
            mailboxes: HashSet::new(),
            signal: false,
            feeds: HashSet::new(),
            events: HashSet::new(),
            manage_packages: false,
            keyvault: HashSet::new(),
        }
    }
}

impl PackagePermissions {
    /// Permissions denying every host capability, matching manifest runtime defaults.
    pub fn deny_all() -> Self {
        Self {
            log: false,
            i18n: false,
            bus: false,
            licensing: false,
            ..Self::default()
        }
    }

    /// Parses host permissions from a package manifest JSON object using the same rules as the runtime
    /// (`server.permissions`, falling back to top-level `permissions` when it is an object).
    /// Returns an error if declared permission fields are malformed so installs fail closed instead of defaulting.
    pub fn from_manifest_value(manifest: &serde_json::Value) -> Result<Self, String> {
        let mut perms = Self::deny_all();
        let server_perms = manifest.get("server").and_then(|s| s.get("permissions"));
        let raw = if let Some(val) = server_perms.filter(|v| !v.is_null()) {
            if !val.is_object() {
                return Err("Manifest server.permissions must be a JSON object".to_string());
            }
            val
        } else {
            match manifest.get("permissions") {
                Some(val) if val.is_object() => val,
                // Arrays hold JS SDK capability lists; absent or null means no host permissions.
                Some(val) if val.is_array() || val.is_null() => return Ok(perms),
                None => return Ok(perms),
                Some(_) => {
                    return Err("Manifest permissions must be a JSON object or SDK capability list".to_string());
                }
            }
        };

        let obj = raw
            .as_object()
            .ok_or_else(|| "Manifest permissions must be a JSON object".to_string())?;
        for (key, value) in obj {
            match key.as_str() {
                "db" => perms.db = parse_bool(key, value)?,
                "kv" => perms.kv = parse_bool(key, value)?,
                "log" => perms.log = parse_bool(key, value)?,
                "i18n" => perms.i18n = parse_bool(key, value)?,
                "bus" => perms.bus = parse_bool(key, value)?,
                "licensing" => perms.licensing = parse_bool(key, value)?,
                "core" => perms.core = parse_bool(key, value)?,
                "manage_packages" => perms.manage_packages = parse_bool(key, value)?,
                "settings" => perms.settings = parse_string_set(key, value)?,
                "secrets" => perms.secrets = parse_string_set(key, value)?,
                "realtime" => perms.realtime = parse_string_set(key, value)?,
                "events" => perms.events = parse_string_set(key, value)?,
                "keyvault" => perms.keyvault = parse_string_set(key, value)?,
                "files" => {
                    perms.files = serde_json::from_value(value.clone())
                        .map_err(|e| format!("Invalid permissions.files: {e}"))?;
                }
                "process" => {
                    perms.process = serde_json::from_value(value.clone())
                        .map_err(|e| format!("Invalid permissions.process: {e}"))?;
                }
                "http" => {
                    perms.http = parse_http_permission(value)?;
                }
                "packages" => {
                    if let Some(enabled) = value.as_bool() {
                        if enabled {
                            perms.packages.insert("*".to_string());
                        }
                    } else {
                        perms.packages = parse_string_set(key, value)?;
                    }
                }
                "p2p" => parse_p2p_permission(value, &mut perms)?,
                other => return Err(format!("Unknown host permission field '{other}'")),
            }
        }
        Ok(perms)
    }

    /// Create permissions granting access to all capabilities.
    pub fn allow_all() -> Self {
        let mut settings = HashSet::new();
        settings.insert("*".to_string());
        let mut secrets = HashSet::new();
        secrets.insert("encrypt".to_string());
        secrets.insert("decrypt".to_string());
        let mut http = HashSet::new();
        http.insert("*".to_string());
        let mut realtime = HashSet::new();
        realtime.insert("*".to_string());
        let mut packages = HashSet::new();
        packages.insert("*".to_string());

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
                    scope: "project".to_string(),
                    access: FileAccess::ReadWrite,
                },
                FileScopePermission {
                    scope: "home".to_string(),
                    access: FileAccess::ReadWrite,
                },
            ],
            secrets,
            process: vec![ProcessPermission {
                program: "*".to_string(),
                args: ProcessArgs::Any,
            }],
            http,
            realtime,
            bus: true,
            p2p: true,
            licensing: true,
            core: true,
            packages,
            mailboxes: HashSet::new(),
            signal: false,
            feeds: HashSet::new(),
            events: HashSet::new(),
            manage_packages: true,
            keyvault: HashSet::from(["*".to_string()]),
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

    /// Check if the package inventory/installer hostcalls are permitted.
    pub fn check_manage_packages(&self) -> Result<(), String> {
        if self.manage_packages {
            Ok(())
        } else {
            Err("permission-denied: manage_packages".to_string())
        }
    }

    /// Check if unlocking the KeyVault `role` is permitted.
    pub fn check_keyvault(&self, role: &str) -> Result<(), String> {
        if self.keyvault.contains("*") || self.keyvault.contains(role) {
            Ok(())
        } else {
            Err(format!("permission-denied: keyvault:{role}"))
        }
    }

    /// Check if the core license store hostcalls (certs, root policy, overview, bundle import) are permitted.
    pub fn check_license_store(&self) -> Result<(), String> {
        if self.licensing {
            Ok(())
        } else {
            Err("permission-denied: licensing".to_string())
        }
    }

    /// Check if sending a mailbox frame under `app` is permitted: own slug or a granted mailbox.
    pub fn check_mailbox_app(&self, package_slug: &str, app: &str) -> Result<(), String> {
        if self.receives_mailbox(package_slug, app) {
            Ok(())
        } else {
            Err(format!("permission-denied: p2p:mailbox:{app}"))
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

        // `project:<id>` is granted by a manifest entry for `project` (or `project:*`): the id is the host's, not the
        // package's, so one entry covers whichever project the owner opened.
        let family = scope.strip_prefix("project:").map(|_| "project");
        let permitted = self
            .files
            .iter()
            .find(|p| p.scope == scope || (family.is_some() && (p.scope == "project" || p.scope == "project:*")));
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

    /// Check if running an external program and arguments is permitted.
    pub fn check_process(&self, program: &str, args: &[String]) -> Result<(), String> {
        let perm = self
            .process
            .iter()
            .find(|p| p.program == program || p.program == "*")
            .ok_or_else(|| format!("permission-denied: process:{program}"))?;

        match &perm.args {
            ProcessArgs::Any => Ok(()),
            ProcessArgs::List(allowed) => {
                if args.first().is_some_and(|first| !allowed.contains(first)) {
                    return Err(format!("permission-denied: process:{program}:args"));
                }
                Ok(())
            }
        }
    }

    /// Check if outbound HTTP access to host and port is permitted.
    pub fn check_http(&self, host: &str, port: u16) -> Result<(), String> {
        if self.http.contains("*")
            || self.http.contains(host)
            || self.http.contains(&format!("{host}:{port}"))
        {
            Ok(())
        } else {
            Err(format!("permission-denied: http-client:{host}"))
        }
    }

    /// Check if publishing to a realtime channel is permitted.
    pub fn check_realtime(&self, package_slug: &str, channel: &str) -> Result<(), String> {
        let plugin_prefix = format!("plugin:{package_slug}");
        let slug_prefix = format!("{package_slug}:");
        if channel == plugin_prefix
            || channel.starts_with(&format!("{plugin_prefix}:"))
            || channel.starts_with(&slug_prefix)
            || self.realtime.contains("*")
            || self.realtime.contains(channel)
        {
            Ok(())
        } else {
            Err(format!("permission-denied: realtime:{channel}"))
        }
    }

    /// Check if publishing to or enqueueing jobs on the bus is permitted.
    pub fn check_bus(&self) -> Result<(), String> {
        if self.bus {
            Ok(())
        } else {
            Err("permission-denied: bus".to_string())
        }
    }

    /// Check if P2P communication is permitted.
    pub fn check_p2p(&self) -> Result<(), String> {
        if self.p2p {
            Ok(())
        } else {
            Err("permission-denied: p2p".to_string())
        }
    }

    /// Check if querying licensing status is permitted.
    pub fn check_licensing(&self, caller_slug: &str, requested_slug: &str) -> Result<(), String> {
        if caller_slug == requested_slug || self.licensing {
            Ok(())
        } else {
            Err(format!("permission-denied: licensing:{requested_slug}"))
        }
    }

    /// Check if core workspace/project operations are permitted.
    pub fn check_core(&self) -> Result<(), String> {
        if self.core {
            Ok(())
        } else {
            Err("permission-denied: core".to_string())
        }
    }

    /// Check if calling another package is permitted.
    pub fn check_packages(&self, target_package: &str) -> Result<(), String> {
        if self.packages.contains("*") || self.packages.contains(target_package) {
            Ok(())
        } else {
            Err(format!("permission-denied: packages:{target_package}"))
        }
    }

    /// Whether inbound P2P mailbox frames for `app` belong to the package `package_slug`.
    pub fn receives_mailbox(&self, package_slug: &str, app: &str) -> bool {
        self.p2p && !app.is_empty() && (app == package_slug || self.mailboxes.contains(app))
    }

    /// Whether inbound P2P feed frames for `app` are granted to this package.
    pub fn receives_feed(&self, app: &str) -> bool {
        self.p2p && !app.is_empty() && self.feeds.contains(app)
    }

    /// Whether the package subscribed to the bus event `name`.
    pub fn subscribes_event(&self, name: &str) -> bool {
        self.events.iter().any(|pattern| match pattern.strip_suffix('*') {
            Some(prefix) => !prefix.is_empty() && name.starts_with(prefix),
            None => pattern == name,
        })
    }
}

fn parse_bool(field: &str, value: &serde_json::Value) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| format!("Invalid permissions.{field}: expected boolean"))
}

fn parse_string_set(field: &str, value: &serde_json::Value) -> Result<HashSet<String>, String> {
    serde_json::from_value::<Vec<String>>(value.clone())
        .map(|items| items.into_iter().collect())
        .map_err(|e| format!("Invalid permissions.{field}: {e}"))
}

fn parse_http_permission(value: &serde_json::Value) -> Result<HashSet<String>, String> {
    if let Some(obj) = value.as_object() {
        for key in obj.keys() {
            if key != "outbound" {
                return Err(format!("Unknown field permissions.http.{key}"));
            }
        }
        return match obj.get("outbound") {
            Some(outbound) => parse_string_set("http.outbound", outbound),
            None => Ok(HashSet::new()),
        };
    }
    parse_string_set("http", value)
}

fn parse_p2p_permission(value: &serde_json::Value, perms: &mut PackagePermissions) -> Result<(), String> {
    if let Some(enabled) = value.as_bool() {
        perms.p2p = enabled;
        return Ok(());
    }
    let Some(p2p) = value.as_object() else {
        return Err("Invalid permissions.p2p: expected boolean or object".to_string());
    };
    for (key, entry) in p2p {
        match key.as_str() {
            "mailboxes" | "mailbox" => {
                let items = parse_string_set(&format!("p2p.{key}"), entry)?;
                perms.mailboxes.extend(items.into_iter().filter(|app| !app.is_empty()));
            }
            "feeds" | "feed" => {
                let items = parse_string_set(&format!("p2p.{key}"), entry)?;
                perms.feeds.extend(items.into_iter().filter(|app| !app.is_empty()));
            }
            "signal" => {
                perms.signal = entry.as_bool().unwrap_or(false);
            }
            other => return Err(format!("Unknown field permissions.p2p.{other}")),
        }
    }
    perms.p2p = !perms.mailboxes.is_empty() || !perms.feeds.is_empty() || perms.signal;
    Ok(())
}
