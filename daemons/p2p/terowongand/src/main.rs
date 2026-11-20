//! `terowongand` — panel↔data-plane bridge for machines that must not carry DLabsOS.
//!
//! Links only the `terowongan` crate and no other kernel module, so a remote runner exposes just
//! a gated byte tunnel (`127.0.0.1:3033` to the panel) with a tunnel-only identity.
//! It only listens: no inbound ports besides iroh discovery/relay traffic.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::{routing::get, Json, Router as AxumRouter};
use iroh::{protocol::Router, Endpoint, SecretKey};
use tracing::{info, warn};

use terowongan::{spawn_forwarders, Inang, StreamProto, StreamState, STREAM_ALPN};

#[derive(Clone)]
struct Terowongan {
    endpoint: Endpoint,
    streams: Arc<StreamState>,
}

impl Inang for Terowongan {
    fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    fn streams(&self) -> &Arc<StreamState> {
        &self.streams
    }

    /// No contact directory here, so the gate always passes; the `peers` list in `streams.json` is the real gate.
    async fn gerbang_kontak(&self, _from: &str) -> Result<(), String> {
        Ok(())
    }

    async fn tandai_hidup(&self, _from: &str) {}

    fn lapisan(&self) -> &'static [&'static str] {
        &["peers"]
    }
}

struct Args {
    addr: SocketAddr,
    identity: PathBuf,
    config: PathBuf,
    p2p_port: u16,
}

impl Args {
    fn parse() -> Self {
        Self::dari(std::env::args().skip(1))
    }

    /// Split from `parse()` so it can be tested.
    fn dari(argv: impl Iterator<Item = String>) -> Self {
        let mut addr = "127.0.0.1:3041".to_string();
        let mut identity = "identity.key".to_string();
        let mut config = "config.json".to_string();
        let mut p2p_port: u16 = 0;

        // Both `--addr 1.2.3.4:5` and `--addr=1.2.3.4:5` (docker-compose/systemd form) must work; an ignored flag silently falls back to defaults.
        let mut it = argv;
        while let Some(arg) = it.next() {
            let (flag, sisip) = match arg.split_once('=') {
                Some((f, v)) => (f.to_string(), Some(v.to_string())),
                None => (arg.clone(), None),
            };
            let mut nilai = || sisip.clone().or_else(|| it.next());
            match flag.as_str() {
                "--addr" => addr = nilai().unwrap_or(addr),
                "--identity" => identity = nilai().unwrap_or(identity),
                "--config" => config = nilai().unwrap_or(config),
                "--p2p-port" => p2p_port = nilai().and_then(|v| v.parse().ok()).unwrap_or(0),
                // Unknown arguments are fatal: a mistyped flag would start the daemon in the wrong place.
                other => {
                    eprintln!("unknown argument: {other}");
                    eprintln!("known: --addr --identity --config --p2p-port");
                    std::process::exit(2);
                }
            }
        }

        Args {
            addr: addr.parse().unwrap_or_else(|_| {
                warn!(addr, "invalid addr, falling back to 127.0.0.1:3041");
                "127.0.0.1:3041".parse().unwrap()
            }),
            identity: PathBuf::from(identity),
            config: PathBuf::from(config),
            p2p_port,
        }
    }

    /// Parent of the identity file, same as `p2pd`; `streams.json` is looked up here.
    fn runtime_dir(&self) -> PathBuf {
        self.identity
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

/// Only the relay/direct-address fields are read; other `config.json` fields (shared with `p2pd`) are ignored.
#[derive(serde::Deserialize, Default)]
struct Config {
    #[serde(default)]
    relay_mode: Option<String>,
    #[serde(default)]
    relay_url: Option<String>,
    #[serde(default)]
    direct_addrs: std::collections::HashMap<String, Vec<String>>,
}

fn load_identity(path: &Path) -> Result<SecretKey> {
    if path.exists() {
        let bytes = std::fs::read(path).with_context(|| format!("read identity {path:?}"))?;
        let arr: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .context("identity must be 32 bytes")?;
        perms_0600(path);
        return Ok(SecretKey::from_bytes(&arr));
    }
    let key = SecretKey::generate();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, key.to_bytes()).with_context(|| format!("write identity {path:?}"))?;
    std::fs::rename(&tmp, path).with_context(|| format!("write identity {path:?}"))?;
    perms_0600(path);
    info!(path = ?path, "new identity created");
    Ok(key)
}

#[cfg(unix)]
fn perms_0600(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}
#[cfg(not(unix))]
fn perms_0600(_p: &Path) {}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    let runtime_dir = args.runtime_dir();
    let secret = load_identity(&args.identity)?;

    let cfg: Config = std::fs::read(&args.config)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();

    let mut builder = Endpoint::builder(iroh::endpoint::presets::N0).secret_key(secret);
    let relay_disabled = cfg
        .relay_mode
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("disabled"))
        || cfg
            .relay_url
            .as_deref()
            .is_some_and(|u| u.eq_ignore_ascii_case("disabled") || u.eq_ignore_ascii_case("none"));

    if relay_disabled {
        builder = builder.relay_mode(iroh::RelayMode::Disabled);
        info!("terowongand: relay disabled (direct-only mode)");
    } else if let Some(url) = cfg.relay_url.as_deref().filter(|s| !s.is_empty()) {
        match url.parse::<iroh::RelayUrl>() {
            Ok(ru) => {
                builder = builder.relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::from(ru)));
                info!(relay = url, "using custom relay (self-hosted)");
            }
            Err(e) => warn!(relay = url, error = %e, "invalid relay_url, falling back to default relay"),
        }
    }
    if !cfg.direct_addrs.is_empty() {
        let lookup = iroh::address_lookup::MemoryLookup::new();
        for (id_str, addrs) in &cfg.direct_addrs {
            if let Ok(eid) = id_str.parse::<iroh::EndpointId>() {
                let parsed: Vec<SocketAddr> = addrs.iter().filter_map(|s| s.parse().ok()).collect();
                if !parsed.is_empty() {
                    lookup.add_endpoint_info(iroh::EndpointAddr::from_parts(
                        eid,
                        parsed.into_iter().map(iroh::TransportAddr::Ip),
                    ));
                }
            }
        }
        builder = builder.address_lookup(lookup);
    }
    if args.p2p_port != 0 {
        builder = builder
            .bind_addr(SocketAddr::from(([0, 0, 0, 0], args.p2p_port)))
            .context("bind_addr p2p-port")?;
    }
    let endpoint = builder.bind().await.context("bind iroh endpoint")?;

    let streams = Arc::new(StreamState::load(&runtime_dir.join("streams.json")));
    let inang = Terowongan { endpoint: endpoint.clone(), streams };

    // Printed because the operator must copy the pubkey into the panel-side `streams.json`.
    info!(
        endpoint_id = %endpoint.id(),
        lapisan = ?inang.lapisan(),
        "terowongand ready — gates active in this binary"
    );

    let _router = Router::builder(endpoint.clone())
        .accept(STREAM_ALPN, StreamProto { inang: inang.clone() })
        .spawn();

    spawn_forwarders(inang.clone());

    let app = AxumRouter::new()
        .route("/healthz", get(|| async { "ok" }))
        // Mirrors p2pd `/identity`; the pubkey is needed for the panel-side `streams.json`.
        .route(
            "/identity",
            get({
                let id = endpoint.id().to_string();
                move || {
                    let id = id.clone();
                    async move { Json(serde_json::json!({ "endpoint_id": id })) }
                }
            }),
        )
        .route(
            "/streams",
            get({
                let inang = inang.clone();
                move || {
                    let inang = inang.clone();
                    async move { Json(terowongan::status(&inang).await) }
                }
            }),
        );

    let listener = tokio::net::TcpListener::bind(args.addr)
        .await
        .with_context(|| format!("bind {}", args.addr))?;
    info!(addr = %args.addr, "diagnostic HTTP listening");
    axum::serve(listener, app).await.context("serve http")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Args {
        Args::dari(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn equals_and_space_forms_are_equivalent() {
        let a = args(&["--addr", "127.0.0.1:9001", "--identity", "/data/identity.key"]);
        let b = args(&["--addr=127.0.0.1:9001", "--identity=/data/identity.key"]);
        assert_eq!(a.addr, b.addr);
        assert_eq!(a.identity, b.identity);
        assert_eq!(a.addr.port(), 9001);
    }

    /// Control: the equivalence test would also pass if both forms were ignored and fell back to defaults.
    #[test]
    fn defaults_differ_from_explicit_values() {
        assert_eq!(args(&[]).addr.port(), 3041);
        assert_ne!(args(&["--addr=127.0.0.1:9001"]).addr.port(), 3041);
    }

    #[test]
    fn runtime_dir_follows_identity_location() {
        assert_eq!(
            args(&["--identity=/data/identity.key"]).runtime_dir(),
            PathBuf::from("/data")
        );
    }
}
