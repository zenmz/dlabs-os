//! Daemon CLI arguments and P2P configuration.

use std::net::SocketAddr;
use std::path::PathBuf;

use std::sync::Arc;
use tracing::{error, warn};

pub type MailboxRouterFn = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;
pub type MailboxListenerFn = Arc<dyn Fn(crate::mailbox::MailboxIncoming) + Send + Sync>;

/// Configuration for the in-process or standalone P2P node.
#[derive(Clone)]
pub struct P2pConfig {
    pub addr: SocketAddr,
    pub identity: PathBuf,
    pub allow_origin: String,
    pub p2p_port: u16,
    pub config: PathBuf,
    pub mailbox_router: Option<MailboxRouterFn>,
    pub mailbox_listener: Option<MailboxListenerFn>,
}

impl std::fmt::Debug for P2pConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("P2pConfig")
            .field("addr", &self.addr)
            .field("identity", &self.identity)
            .field("allow_origin", &self.allow_origin)
            .field("p2p_port", &self.p2p_port)
            .field("config", &self.config)
            .field("has_mailbox_router", &self.mailbox_router.is_some())
            .field("has_mailbox_listener", &self.mailbox_listener.is_some())
            .finish()
    }
}

impl Default for P2pConfig {
    fn default() -> Self {
        Self {
            addr: "127.0.0.1:3040".parse().expect("valid default addr"),
            identity: PathBuf::from("identity.key"),
            allow_origin: "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758".to_string(),
            p2p_port: 0,
            config: PathBuf::from("config.json"),
            mailbox_router: None,
            mailbox_listener: None,
        }
    }
}

impl P2pConfig {
    pub fn new(addr: SocketAddr, identity: PathBuf, config: PathBuf) -> Self {
        Self {
            addr,
            identity,
            allow_origin: "http://server.test:5758,http://localhost:5758,http://127.0.0.1:5758".to_string(),
            p2p_port: 0,
            config,
            mailbox_router: None,
            mailbox_listener: None,
        }
    }

    pub fn parse() -> Self {
        Self::parse_cli()
    }

    pub fn parse_cli() -> Self {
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
                other => warn!(flag = other, "unknown argument, ignored"),
            }
        }
        P2pConfig {
            addr: addr.parse().unwrap_or_else(|_| {
                error!(addr, "invalid addr, falling back to 127.0.0.1:3040");
                "127.0.0.1:3040".parse().unwrap()
            }),
            identity: PathBuf::from(identity),
            allow_origin,
            p2p_port,
            config: PathBuf::from(config),
            mailbox_router: None,
            mailbox_listener: None,
        }
    }

    /// Runtime dir is the identity file's parent; all kernel stores live there.
    pub fn runtime_dir(&self) -> PathBuf {
        self.identity
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

pub(crate) type Args = P2pConfig;
