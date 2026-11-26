//! Typed application configuration.

use crate::error::ConfigError;
use crate::package_roots::PackageRoots;
use crate::ports::PortLayout;
use crate::profile::Profile;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Node secrets imported from a legacy `.env` or generated on first run (stored in `config.toml`, mode 0600).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Secrets {
    /// Laravel-compatible `APP_KEY` (`base64:...`) used for encrypted columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_key: Option<String>,
    /// Comma separated `APP_PREVIOUS_KEYS` accepted for decryption.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_previous_keys: Option<String>,
    /// Bearer token of the `/mcp/dlabs` server (`AICHAT_MCP_TOKEN`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp_token: Option<String>,
    /// Unsplash API access key (`UNSPLASH_ACCESS_KEY`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsplash_access_key: Option<String>,
    /// TURN shared secret (`P2P_TURN_SECRET`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p2p_turn_secret: Option<String>,
}

/// Pusher-protocol application credentials (former `REVERB_APP_*`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RealtimeKeys {
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub app_key: String,
    #[serde(default)]
    pub app_secret: String,
}

impl RealtimeKeys {
    /// True when all three credentials are present.
    pub fn is_complete(&self) -> bool {
        !self.app_id.is_empty() && !self.app_key.is_empty() && !self.app_secret.is_empty()
    }
}

/// Legacy migration behavior.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyConfig {
    /// Packages and workspace features that must use legacy implementations.
    #[serde(default)]
    pub force_legacy: Vec<String>,
}

/// Top-level configuration for DLabsOS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Active runtime profile.
    pub profile: Profile,
    /// Root data directory for databases, package data, keys, and logs.
    pub data_dir: PathBuf,
    /// Root holding the shipped `public/`, `resources/themes/` and built-in `plugins/` + `widgets/` (defaults to `data_dir`).
    pub workspace_root: PathBuf,
    /// Writable root receiving installed `plugins/` + `widgets/` and `projects/`; `None` installs into `workspace_root`.
    #[serde(default)]
    pub install_root: Option<PathBuf>,
    /// Legacy Laravel install imported on first run, if any.
    pub legacy_path: Option<PathBuf>,
    /// Log level filter string.
    pub log_level: String,
    /// Offset added to every default port (`DLABS_PORT_OFFSET`).
    #[serde(default)]
    pub port_offset: i32,
    /// Complete network port layout.
    pub ports: PortLayout,
    /// Node secrets.
    #[serde(default)]
    pub secrets: Secrets,
    /// Realtime (Pusher protocol) credentials.
    #[serde(default)]
    pub realtime: RealtimeKeys,
    /// Legacy migration settings.
    #[serde(default)]
    pub legacy: LegacyConfig,
}

/// Partial configuration representation for file-based deserialization.
#[derive(Debug, Default, Deserialize)]
pub struct FileConfig {
    pub profile: Option<Profile>,
    pub data_dir: Option<PathBuf>,
    pub workspace_root: Option<PathBuf>,
    pub install_root: Option<PathBuf>,
    pub legacy_path: Option<PathBuf>,
    pub log_level: Option<String>,
    pub ports: Option<FilePortLayout>,
    pub secrets: Option<Secrets>,
    pub realtime: Option<RealtimeKeys>,
    pub legacy: Option<LegacyConfig>,
}

/// Partial port layout for file-based deserialization.
#[derive(Debug, Default, Deserialize)]
pub struct FilePortLayout {
    pub core: Option<u16>,
    pub realtime: Option<u16>,
    pub p2p: Option<u16>,
    pub metrics: Option<u16>,
    pub pty: Option<u16>,
    pub runner: Option<u16>,
    pub ai_chat: Option<u16>,
    pub code_server: Option<u16>,
    pub legacy: Option<u16>,
}

impl Config {
    /// Resolves default system data directory per OS.
    pub fn default_data_dir(profile: Profile) -> Result<PathBuf, ConfigError> {
        let base = ProjectDirs::from("id", "dlabs", "DLabsOS")
            .map(|proj| proj.data_dir().to_path_buf())
            .ok_or(ConfigError::NoSystemDataDir)?;

        if profile.is_dev() {
            Ok(base.join("dev"))
        } else {
            Ok(base)
        }
    }

    /// Builds a configuration rooted at `data_dir` with production ports and no file or env layering.
    pub fn for_data_dir(data_dir: PathBuf) -> Self {
        Self {
            profile: Profile::Production,
            workspace_root: data_dir.clone(),
            install_root: None,
            data_dir,
            legacy_path: None,
            log_level: "info".to_string(),
            port_offset: 0,
            ports: PortLayout::for_profile(Profile::Production),
            secrets: Secrets::default(),
            realtime: RealtimeKeys::default(),
            legacy: LegacyConfig::default(),
        }
    }

    /// Core SQLite database (`{data_dir}/core.sqlite`).
    pub fn core_db_path(&self) -> PathBuf {
        self.data_dir.join("core.sqlite")
    }

    /// Base directory of per-package data (`{data_dir}/packages/{slug}/data.sqlite`, `files/`).
    pub fn packages_data_dir(&self) -> PathBuf {
        self.data_dir.join("packages")
    }

    /// Application storage (former Laravel `storage/`), e.g. `storage/app/public`.
    pub fn storage_dir(&self) -> PathBuf {
        self.data_dir.join("storage")
    }

    /// Embedded P2P node state (identity, mailbox, config).
    pub fn p2p_dir(&self) -> PathBuf {
        self.data_dir.join("p2p")
    }

    /// Runtime state of embedded services and supervised daemons.
    pub fn daemons_dir(&self) -> PathBuf {
        self.data_dir.join("daemons")
    }

    /// Log directory.
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    /// Path of the active `config.toml`.
    pub fn config_file_path(&self) -> PathBuf {
        self.data_dir.join("config.toml")
    }

    /// Loads configuration with optional profile and config file overrides.
    pub fn load(
        profile_override: Option<Profile>,
        config_path_override: Option<&Path>,
    ) -> Result<Self, ConfigError> {
        let env_profile = std::env::var("DLABS_PROFILE")
            .ok()
            .and_then(|v| Profile::from_str(&v).ok());
        let mut profile = profile_override
            .or(env_profile)
            .unwrap_or(Profile::Production);

        let env_data_dir = std::env::var("DLABS_DATA_DIR").ok().map(PathBuf::from);
        let mut data_dir = match &env_data_dir {
            Some(d) => d.clone(),
            None => Self::default_data_dir(profile)?,
        };

        let mut workspace_root: Option<PathBuf> = None;
        let mut install_root: Option<PathBuf> = None;
        let mut legacy_path: Option<PathBuf> = None;
        let mut log_level: Option<String> = None;
        let mut file_ports = FilePortLayout::default();
        let mut secrets = Secrets::default();
        let mut realtime = RealtimeKeys::default();
        let mut legacy = LegacyConfig::default();

        let config_path = config_path_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| data_dir.join("config.toml"));

        if config_path.is_file() {
            let content =
                std::fs::read_to_string(&config_path).map_err(|source| ConfigError::Io {
                    path: config_path.clone(),
                    source,
                })?;

            let file_cfg: FileConfig =
                toml::from_str(&content).map_err(|source| ConfigError::TomlParse {
                    path: config_path.clone(),
                    source,
                })?;

            if let Some(p) = file_cfg.profile
                && profile_override.is_none()
                && env_profile.is_none()
            {
                profile = p;
            }
            if let Some(d) = file_cfg.data_dir
                && env_data_dir.is_none()
            {
                data_dir = d;
            }
            workspace_root = file_cfg.workspace_root;
            install_root = file_cfg.install_root;
            legacy_path = file_cfg.legacy_path;
            log_level = file_cfg.log_level;
            if let Some(fp) = file_cfg.ports {
                file_ports = fp;
            }
            if let Some(s) = file_cfg.secrets {
                secrets = s;
            }
            if let Some(r) = file_cfg.realtime {
                realtime = r;
            }
            if let Some(l) = file_cfg.legacy {
                legacy = l;
            }
        }

        let port_offset = match std::env::var("DLABS_PORT_OFFSET") {
            Ok(v) => v.trim().parse::<i32>().map_err(|_| ConfigError::InvalidPort {
                var: "DLABS_PORT_OFFSET".to_string(),
                value: v,
            })?,
            Err(_) => 0,
        };

        let mut ports = PortLayout::for_profile(profile);
        let overrides = [
            (&mut ports.core, file_ports.core),
            (&mut ports.realtime, file_ports.realtime),
            (&mut ports.p2p, file_ports.p2p),
            (&mut ports.metrics, file_ports.metrics),
            (&mut ports.pty, file_ports.pty),
            (&mut ports.runner, file_ports.runner),
            (&mut ports.ai_chat, file_ports.ai_chat),
            (&mut ports.legacy, file_ports.legacy),
        ];
        for (target, value) in overrides {
            if let Some(v) = value {
                *target = v;
            }
        }
        if port_offset != 0 {
            ports = ports.offset_by(port_offset)?;
        }

        Self::override_port_from_env("DLABS_PORT_CORE", &mut ports.core)?;
        Self::override_port_from_env("DLABS_PORT_REALTIME", &mut ports.realtime)?;
        Self::override_port_from_env("DLABS_PORT_P2P", &mut ports.p2p)?;
        Self::override_port_from_env("DLABS_PORT_METRICS", &mut ports.metrics)?;
        Self::override_port_from_env("DLABS_PORT_PTY", &mut ports.pty)?;
        Self::override_port_from_env("DLABS_PORT_RUNNER", &mut ports.runner)?;
        Self::override_port_from_env("DLABS_PORT_AI_CHAT", &mut ports.ai_chat)?;
        Self::override_port_from_env("DLABS_PORT_CODE_SERVER", &mut ports.code_server)?;

        if let Ok(root) = std::env::var("DLABS_WORKSPACE_ROOT") {
            workspace_root = Some(PathBuf::from(root));
        }
        if let Ok(root) = std::env::var("DLABS_INSTALL_ROOT") {
            install_root = Some(PathBuf::from(root));
        }
        if let Ok(lp) = std::env::var("DLABS_LEGACY_PATH") {
            legacy_path = Some(PathBuf::from(lp));
        }
        let env_secret = |var: &str, target: &mut Option<String>| {
            if let Ok(v) = std::env::var(var)
                && !v.is_empty()
            {
                *target = Some(v);
            }
        };
        env_secret("APP_KEY", &mut secrets.app_key);
        env_secret("APP_PREVIOUS_KEYS", &mut secrets.app_previous_keys);
        env_secret("AICHAT_MCP_TOKEN", &mut secrets.mcp_token);
        env_secret("UNSPLASH_ACCESS_KEY", &mut secrets.unsplash_access_key);
        env_secret("P2P_TURN_SECRET", &mut secrets.p2p_turn_secret);
        let log_level = std::env::var("DLABS_LOG_LEVEL")
            .ok()
            .or(log_level)
            .unwrap_or_else(|| {
                if profile.is_dev() {
                    "debug".to_string()
                } else {
                    "info".to_string()
                }
            });

        Ok(Self {
            profile,
            workspace_root: workspace_root.unwrap_or_else(|| data_dir.clone()),
            install_root,
            data_dir,
            legacy_path,
            log_level,
            port_offset,
            ports,
            secrets,
            realtime,
            legacy,
        })
    }

    /// Persists `secrets` and `realtime` into `config.toml`, keeping other keys, with owner-only permissions.
    pub fn persist_secrets(&self) -> Result<(), ConfigError> {
        let path = self.config_file_path();
        let mut doc: toml::Table = if path.is_file() {
            let content = std::fs::read_to_string(&path).map_err(|source| ConfigError::Io {
                path: path.clone(),
                source,
            })?;
            toml::from_str(&content).map_err(|source| ConfigError::TomlParse {
                path: path.clone(),
                source,
            })?
        } else {
            toml::Table::new()
        };
        let secrets = toml::Table::try_from(&self.secrets).map_err(ConfigError::TomlSerialize)?;
        let realtime = toml::Table::try_from(&self.realtime).map_err(ConfigError::TomlSerialize)?;
        doc.insert("secrets".to_string(), toml::Value::Table(secrets));
        doc.insert("realtime".to_string(), toml::Value::Table(realtime));
        let rendered = toml::to_string(&doc).map_err(ConfigError::TomlSerialize)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        std::fs::write(&path, rendered).map_err(|source| ConfigError::Io {
            path: path.clone(),
            source,
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(
                |source| ConfigError::Io {
                    path: path.clone(),
                    source,
                },
            )?;
        }
        Ok(())
    }

    /// Fills secrets a fresh install lacks (what `env:init` did) and persists them; returns true when anything was generated.
    pub fn ensure_secrets(&mut self) -> Result<bool, ConfigError> {
        use base64::Engine;
        use rand::{Rng, RngCore};
        let random_hex = |len: usize| {
            let mut bytes = vec![0u8; len];
            rand::rng().fill_bytes(&mut bytes);
            hex::encode(bytes)
        };
        let mut generated = false;
        if self.secrets.app_key.as_deref().is_none_or(str::is_empty) {
            let mut key = [0u8; 32];
            rand::rng().fill_bytes(&mut key);
            self.secrets.app_key = Some(format!("base64:{}", base64::engine::general_purpose::STANDARD.encode(key)));
            generated = true;
        }
        if self.secrets.mcp_token.as_deref().is_none_or(str::is_empty) {
            self.secrets.mcp_token = Some(random_hex(16));
            generated = true;
        }
        if !self.realtime.is_complete() {
            self.realtime = RealtimeKeys {
                app_id: rand::rng().random_range(1_000_000..=9_999_999u32).to_string(),
                app_key: random_hex(10),
                app_secret: random_hex(10),
            };
            generated = true;
        }
        if generated {
            self.persist_secrets()?;
        }
        Ok(generated)
    }

    /// Adopts the nearest ancestor of the executable or cwd that contains `plugins/`, unless `DLABS_WORKSPACE_ROOT` is set.
    pub fn adopt_package_workspace_root(&mut self) -> bool {
        if std::env::var_os("DLABS_WORKSPACE_ROOT").is_some() {
            return true;
        }
        let executable = std::env::current_exe().ok();
        let current_dir = std::env::current_dir().ok();
        let found = executable
            .as_deref()
            .and_then(std::path::Path::parent)
            .into_iter()
            .chain(current_dir.as_deref())
            .flat_map(std::path::Path::ancestors)
            .find(|path| path.join("plugins").is_dir())
            .map(PathBuf::from);
        match found {
            Some(root) => {
                self.workspace_root = root;
                true
            }
            None => false,
        }
    }

    /// Adopts a shipped bundle holding `plugins/` (the packaged desktop app) unless `DLABS_WORKSPACE_ROOT` is set;
    /// installs then go to `{data_dir}/workspace` unless `install_root` is configured.
    pub fn adopt_bundle_root(&mut self, bundle_root: &Path) -> bool {
        if std::env::var_os("DLABS_WORKSPACE_ROOT").is_some() || !bundle_root.join("plugins").is_dir() {
            return false;
        }
        self.workspace_root = bundle_root.to_path_buf();
        self.install_root.get_or_insert_with(|| self.data_dir.join("workspace"));
        true
    }

    /// Read-only bundle root and writable install root of packages.
    pub fn package_roots(&self) -> PackageRoots<'_> {
        PackageRoots::new(&self.workspace_root, self.install_root.as_deref().unwrap_or(&self.workspace_root))
    }

    fn override_port_from_env(var: &str, target: &mut u16) -> Result<(), ConfigError> {
        if let Ok(val) = std::env::var(var) {
            *target = val.parse::<u16>().map_err(|_| ConfigError::InvalidPort {
                var: var.to_string(),
                value: val,
            })?;
        }
        Ok(())
    }
}
