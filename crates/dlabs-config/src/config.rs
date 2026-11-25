//! Typed application configuration.

use crate::error::ConfigError;
use crate::ports::PortLayout;
use crate::profile::Profile;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Legacy migration and strangler proxy settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyConfig {
    /// List of module names forced to remain on legacy backend regardless of ownership.toml.
    #[serde(default)]
    pub force_legacy: Vec<String>,
}

/// Top-level configuration for DLabsOS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// Active runtime profile.
    pub profile: Profile,
    /// Root data directory for app storage, databases, and logs.
    pub data_dir: PathBuf,
    /// Optional path to legacy Laravel repository for supervised sidecars.
    pub legacy_path: Option<PathBuf>,
    /// Log level filter string.
    pub log_level: String,
    /// Complete network port layout.
    pub ports: PortLayout,
    /// Legacy strangler proxy configuration.
    #[serde(default)]
    pub legacy: LegacyConfig,
}

/// Partial configuration representation for file-based deserialization.
#[derive(Debug, Default, Deserialize)]
pub struct FileConfig {
    pub profile: Option<Profile>,
    pub data_dir: Option<PathBuf>,
    pub legacy_path: Option<PathBuf>,
    pub log_level: Option<String>,
    pub ports: Option<FilePortLayout>,
    pub legacy: Option<LegacyConfig>,
}

/// Partial port layout for file-based deserialization.
#[derive(Debug, Default, Deserialize)]
pub struct FilePortLayout {
    pub core: Option<u16>,
    pub legacy: Option<u16>,
    pub realtime: Option<u16>,
    pub p2p: Option<u16>,
    pub metrics: Option<u16>,
    pub pty: Option<u16>,
    pub runner: Option<u16>,
    pub ai_chat: Option<u16>,
    pub code_server: Option<u16>,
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

    /// Resolves the path to the legacy Laravel backend.
    ///
    /// Priority:
    /// 1. Explicitly configured `legacy_path`
    /// 2. Sibling development worktree `../core-rust-dev` (if artisan exists)
    /// 3. Current directory `.` (if artisan exists)
    /// 4. Fallback default `../core-rust-dev`
    pub fn resolve_legacy_path(&self) -> PathBuf {
        if let Some(ref p) = self.legacy_path {
            return p.clone();
        }

        let dev_worktree = Path::new("../core-rust-dev");
        if dev_worktree.is_dir() && dev_worktree.join("artisan").is_file() {
            return PathBuf::from("../core-rust-dev");
        }

        let current = Path::new("artisan");
        if current.is_file() {
            return PathBuf::from(".");
        }

        PathBuf::from("../core-rust-dev")
    }

    /// Loads configuration with optional profile and config file overrides.
    pub fn load(
        profile_override: Option<Profile>,
        config_path_override: Option<&Path>,
    ) -> Result<Self, ConfigError> {
        let env_profile = std::env::var("DLABS_PROFILE")
            .ok()
            .and_then(|v| Profile::from_str(&v).ok());
        let profile = profile_override
            .or(env_profile)
            .unwrap_or(Profile::Production);

        let mut data_dir = if let Ok(custom_data) = std::env::var("DLABS_DATA_DIR") {
            PathBuf::from(custom_data)
        } else {
            Self::default_data_dir(profile)?
        };

        let mut legacy_path = std::env::var("DLABS_LEGACY_PATH").ok().map(PathBuf::from);
        let mut log_level = if profile.is_dev() {
            "debug".to_string()
        } else {
            "info".to_string()
        };
        let mut ports = PortLayout::for_profile(profile);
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

            if let Some(l) = file_cfg.legacy {
                legacy = l;
            }

            if let Some(p) = file_cfg.profile
                && profile_override.is_none()
                && env_profile.is_none()
            {
                ports = PortLayout::for_profile(p);
            }
            if let Some(d) = file_cfg.data_dir
                && std::env::var("DLABS_DATA_DIR").is_err()
            {
                data_dir = d;
            }
            if let Some(l) = file_cfg.legacy_path
                && legacy_path.is_none()
            {
                legacy_path = Some(l);
            }
            if let Some(ll) = file_cfg.log_level {
                log_level = ll;
            }
            if let Some(fp) = file_cfg.ports {
                if let Some(v) = fp.core {
                    ports.core = v;
                }
                if let Some(v) = fp.legacy {
                    ports.legacy = v;
                }
                if let Some(v) = fp.realtime {
                    ports.realtime = v;
                }
                if let Some(v) = fp.p2p {
                    ports.p2p = v;
                }
                if let Some(v) = fp.metrics {
                    ports.metrics = v;
                }
                if let Some(v) = fp.pty {
                    ports.pty = v;
                }
                if let Some(v) = fp.runner {
                    ports.runner = v;
                }
                if let Some(v) = fp.ai_chat {
                    ports.ai_chat = v;
                }
                if let Some(v) = fp.code_server {
                    ports.code_server = v;
                }
            }
        }

        if let Ok(lvl) = std::env::var("DLABS_LOG_LEVEL") {
            log_level = lvl;
        }
        if let Ok(lp) = std::env::var("DLABS_LEGACY_PATH") {
            legacy_path = Some(PathBuf::from(lp));
        }

        Self::override_port_from_env("DLABS_PORT_CORE", &mut ports.core)?;
        Self::override_port_from_env("DLABS_PORT_LEGACY", &mut ports.legacy)?;
        Self::override_port_from_env("DLABS_PORT_REALTIME", &mut ports.realtime)?;
        Self::override_port_from_env("DLABS_PORT_P2P", &mut ports.p2p)?;
        Self::override_port_from_env("DLABS_PORT_METRICS", &mut ports.metrics)?;
        Self::override_port_from_env("DLABS_PORT_PTY", &mut ports.pty)?;
        Self::override_port_from_env("DLABS_PORT_RUNNER", &mut ports.runner)?;
        Self::override_port_from_env("DLABS_PORT_AI_CHAT", &mut ports.ai_chat)?;
        Self::override_port_from_env("DLABS_PORT_CODE_SERVER", &mut ports.code_server)?;

        if let Ok(force_env) = std::env::var("DLABS_FORCE_LEGACY") {
            let extra: Vec<String> = force_env
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            legacy.force_legacy.extend(extra);
        }

        Ok(Self {
            profile,
            data_dir,
            legacy_path,
            log_level,
            ports,
            legacy,
        })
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
