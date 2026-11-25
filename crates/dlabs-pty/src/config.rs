//! Configuration and token management for the PTY service.

use rand::RngCore;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use tracing::warn;

/// Configuration options for termd and the embedded PTY service.
#[derive(Debug, Clone)]
pub struct PtyConfig {
    /// HTTP/WebSocket listen address (e.g. 127.0.0.1:3031).
    pub addr: SocketAddr,
    /// Path to file containing the shared auth token.
    pub token_file: Option<PathBuf>,
    /// Authentication token string.
    pub token: String,
    /// Allowed CORS origins (comma-separated or "*").
    pub allow_origin: String,
    /// Shell command or path (default: $SHELL or /bin/zsh).
    pub shell: String,
    /// Tmux backing mode: "auto", "on", or "off".
    pub tmux: String,
    /// Maximum concurrent in-memory sessions before eviction.
    pub max_sessions: usize,
    /// Scrollback ring buffer capacity per session in bytes (default 256 KB).
    pub ring_cap: usize,
}

impl Default for PtyConfig {
    fn default() -> Self {
        #[cfg(target_os = "windows")]
        let default_shell = std::env::var("COMSPEC").unwrap_or_else(|_| "powershell.exe".to_string());
        #[cfg(not(target_os = "windows"))]
        let default_shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());

        Self {
            addr: SocketAddr::from(([127, 0, 0, 1], 3031)),
            token_file: None,
            token: random_token(),
            allow_origin: "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758"
                .to_string(),
            shell: default_shell,
            tmux: "auto".to_string(),
            max_sessions: 50,
            ring_cap: 256 * 1024,
        }
    }
}

impl PtyConfig {
    /// Parses CLI flags matching the Go termd flags (`-addr`, `-token-file`, etc.).
    pub fn parse_cli() -> Self {
        let mut cfg = Self::default();
        let mut it = std::env::args().skip(1);

        while let Some(arg) = it.next() {
            let flag = arg.trim_start_matches('-');
            match flag {
                "addr" => {
                    if let Some(val) = it.next() {
                        if let Ok(addr) = val.parse() {
                            cfg.addr = addr;
                        } else {
                            warn!(addr = val, "invalid addr flag, keeping default");
                        }
                    }
                }
                "token-file" => {
                    if let Some(val) = it.next() {
                        let path = PathBuf::from(val);
                        if let Ok(tok) = load_or_create_token(Some(&path)) {
                            cfg.token = tok;
                            cfg.token_file = Some(path);
                        }
                    }
                }
                "allow-origin" => {
                    if let Some(val) = it.next() {
                        cfg.allow_origin = val;
                    }
                }
                "shell" => {
                    if let Some(val) = it.next() {
                        cfg.shell = val;
                    }
                }
                "tmux" => {
                    if let Some(val) = it.next() {
                        cfg.tmux = val;
                    }
                }
                other => {
                    warn!(flag = other, "unknown CLI argument, ignored");
                }
            }
        }

        cfg
    }
}

/// Generates a cryptographically random 48-character hex token (24 bytes).
pub fn random_token() -> String {
    let mut bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Loads an existing token from file or generates a new one and saves it with restricted permissions (0600).
pub fn load_or_create_token(path: Option<&Path>) -> std::io::Result<String> {
    let Some(path) = path else {
        return Ok(random_token());
    };

    if let Ok(content) = std::fs::read_to_string(path) {
        let trimmed = content.trim();
        if trimmed.len() >= 16 {
            return Ok(trimmed.to_string());
        }
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let token = random_token();
    std::fs::write(path, token.as_bytes())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        let _ = std::fs::set_permissions(path, perms);
    }

    Ok(token)
}
