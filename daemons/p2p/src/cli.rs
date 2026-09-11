//! Argumen CLI daemon.

use std::net::SocketAddr;
use std::path::PathBuf;

use tracing::{error, warn};

pub(crate) struct Args {
    pub(crate) addr: SocketAddr,
    pub(crate) identity: PathBuf,
    pub(crate) allow_origin: String,
    pub(crate) p2p_port: u16,
    pub(crate) config: PathBuf,
}

impl Args {
    pub(crate) fn parse() -> Self {
        let mut addr = "127.0.0.1:3040".to_string();
        let mut identity = "identity.key".to_string();
        let mut allow_origin =
            "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758".to_string();
        let mut p2p_port: u16 = 0;
        let mut config = "config.json".to_string();

        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            match flag.as_str() {
                "--addr" => addr = it.next().unwrap_or(addr),
                "--identity" => identity = it.next().unwrap_or(identity),
                "--allow-origin" => allow_origin = it.next().unwrap_or(allow_origin),
                "--p2p-port" => p2p_port = it.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                "--config" => config = it.next().unwrap_or(config),
                other => warn!(flag = other, "argumen tak dikenal, diabaikan"),
            }
        }
        Args {
            addr: addr.parse().unwrap_or_else(|_| {
                error!(addr, "addr invalid, fallback 127.0.0.1:3040");
                "127.0.0.1:3040".parse().unwrap()
            }),
            identity: PathBuf::from(identity),
            allow_origin,
            p2p_port,
            config: PathBuf::from(config),
        }
    }

    /// Direktori runtime = induk file identity (semua store kernel tinggal di sini).
    pub(crate) fn runtime_dir(&self) -> PathBuf {
        self.identity
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }
}
