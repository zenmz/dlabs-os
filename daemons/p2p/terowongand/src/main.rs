//! `terowongand` — jembatan panel↔data plane untuk mesin yang tak boleh membawa DLabsOS.
//!
//! Runner jauh DMigrasi (`plugins/DMigrasi/docs/19-runner-jauh.md`) menaruh
//! `dmigrasid` di mesin lain — di dalam jaringan sumber, memegang kredensial database
//! produksi. Yang dibutuhkannya dari kernel P2P cuma satu pipa: terowongan byte berpagar
//! yang menyeberangkan `127.0.0.1:3033` ke panel. Menjalankan `p2pd` utuh di sana berarti
//! menaruh mailbox, doc, feed, blob, custody, CA, dan direktori kontak di mesin yang
//! justru paling tak boleh punya permukaan gagal tambahan — dan `identity.key`-nya jadi
//! identitas DLabsOS penuh, bukan identitas satu terowongan.
//!
//! Biner ini karena itu memuat crate `terowongan` dan tak satu pun modul kernel lain.
//! Kodenya sama persis dengan yang dipakai `p2pd`; yang berbeda cuma pagar yang tersedia,
//! dan perbedaan itu DINYATAKAN (`lapisan` di `GET /streams`, dan dicetak saat menyala).
//!
//! Arah sambungan tak berubah: mesin ini tak pernah menembak panel. Ia mendengar, dan
//! satu-satunya lalu lintas keluarnya adalah discovery/relay iroh — nol port masuk.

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

    /// Tak ada direktori kontak di biner ini, jadi gerbangnya lolos selalu — dan itu
    /// dinyatakan di [`Inang::lapisan`], bukan didiamkan.
    ///
    /// Yang menahan beban tetap daftar `peers` di `streams.json`, sama seperti di `p2pd`:
    /// gerbang kontak di sana memang bukan lapisan kedua yang berdiri sendiri (jembatan
    /// mDNS menjadikan tetangga LAN kontak dikenal dengan sendirinya). Yang hilang di sini
    /// cuma kemudahannya — mencabut peer dilakukan di `streams.json`, satu tempat.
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

    /// Terpisah dari `parse()` supaya bisa DIUJI. Bentuk `--flag=nilai` yang diabaikan
    /// tak bisa ditemukan dengan membaca kode — tiap barisnya benar sendiri-sendiri; yang
    /// menemukannya harness yang menjalankan daemonnya, berjam-jam kemudian.
    fn dari(argv: impl Iterator<Item = String>) -> Self {
        let mut addr = "127.0.0.1:3041".to_string();
        let mut identity = "identity.key".to_string();
        let mut config = "config.json".to_string();
        let mut p2p_port: u16 = 0;

        // Dua bentuk diterima: `--addr 1.2.3.4:5` dan `--addr=1.2.3.4:5`. Bentuk kedua
        // yang dipakai `command:` docker-compose dan `ExecStart=` systemd, dan menolaknya
        // TIDAK berbunyi seperti penolakan: flag yang diabaikan berarti daemon mendengar
        // di alamat bawaan dan menaruh identity di direktori bawaan — berjalan sehat,
        // di tempat yang bukan tempatnya, dengan satu baris WARN sebagai satu-satunya
        // gejala. Terjadi persis begitu di harness lintas mesin.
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
                // Argumen tak dikenal MEMATIKAN, bukan diperingatkan: salah ketik flag
                // menghasilkan daemon yang menyala di tempat yang salah, dan itu jauh
                // lebih mahal daripada berhenti dengan pesan.
                other => {
                    eprintln!("argumen tak dikenal: {other}");
                    eprintln!("yang dikenal: --addr --identity --config --p2p-port");
                    std::process::exit(2);
                }
            }
        }

        Args {
            addr: addr.parse().unwrap_or_else(|_| {
                warn!(addr, "addr invalid, fallback 127.0.0.1:3041");
                "127.0.0.1:3041".parse().unwrap()
            }),
            identity: PathBuf::from(identity),
            config: PathBuf::from(config),
            p2p_port,
        }
    }

    /// Runtime dir = induk berkas identity, sama seperti `p2pd`. `streams.json` dicari di
    /// sana, dan menyimpangkannya berarti dua daemon di satu mesin membaca config yang
    /// berbeda dari yang dikira orang yang menaruhnya.
    fn runtime_dir(&self) -> PathBuf {
        self.identity
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    }
}

/// Hanya `relay_url` yang dibaca. Field lain di `config.json` (kalau berkasnya kebetulan
/// milik `p2pd`) diabaikan tanpa galat — biner ini memang tak punya urusan dengan mereka.
#[derive(serde::Deserialize, Default)]
struct Config {
    #[serde(default)]
    relay_mode: Option<String>,
    #[serde(default)]
    relay_url: Option<String>,
    #[serde(default)]
    direct_addrs: std::collections::HashMap<String, Vec<String>>,
}

fn muat_identity(path: &Path) -> Result<SecretKey> {
    if path.exists() {
        let bytes = std::fs::read(path).with_context(|| format!("baca identity {path:?}"))?;
        let arr: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .context("identity harus 32 byte")?;
        perms_0600(path);
        return Ok(SecretKey::from_bytes(&arr));
    }
    let key = SecretKey::generate();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, key.to_bytes()).with_context(|| format!("tulis identity {path:?}"))?;
    std::fs::rename(&tmp, path).with_context(|| format!("tulis identity {path:?}"))?;
    perms_0600(path);
    info!(path = ?path, "identitas baru dibuat");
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
    let secret = muat_identity(&args.identity)?;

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
        info!("terowongand: relay dinonaktifkan (direct-only mode)");
    } else if let Some(url) = cfg.relay_url.as_deref().filter(|s| !s.is_empty()) {
        match url.parse::<iroh::RelayUrl>() {
            Ok(ru) => {
                builder = builder.relay_mode(iroh::RelayMode::Custom(iroh::RelayMap::from(ru)));
                info!(relay = url, "pakai relay custom (self-host)");
            }
            Err(e) => warn!(relay = url, error = %e, "relay_url invalid, fallback relay default"),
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

    // Pubkey-nya DICETAK, bukan cuma tersimpan di berkas: yang memasang mesin ini harus
    // menuliskannya di `streams.json` sisi panel, dan menggalinya dari identity.key
    // butuh alat yang tak ada di mesin jauh.
    info!(
        endpoint_id = %endpoint.id(),
        lapisan = ?inang.lapisan(),
        "terowongand siap — pagar yang berlaku di biner ini"
    );

    let _router = Router::builder(endpoint.clone())
        .accept(STREAM_ALPN, StreamProto { inang: inang.clone() })
        .spawn();

    spawn_forwarders(inang.clone());

    let app = AxumRouter::new()
        .route("/healthz", get(|| async { "ok" }))
        // Sejajar `/identity` p2pd, dan bukan kemewahan: pubkey mesin ini harus
        // dituliskan di `streams.json` sisi panel, dan menggalinya dari identity.key
        // butuh alat yang tak ada di mesin jauh.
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
    info!(addr = %args.addr, "diagnostik HTTP mendengar");
    axum::serve(listener, app).await.context("serve http")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Args {
        Args::dari(v.iter().map(|s| s.to_string()))
    }

    /// Kedua bentuk WAJIB menghasilkan hal yang sama. Yang gagal di lapangan bentuk `=`:
    /// ia diabaikan, daemon menyala di alamat bawaan, dan satu-satunya gejalanya baris
    /// WARN di log container yang tak dibaca siapa pun.
    #[test]
    fn bentuk_sama_dengan_dan_tanpa_sama_dengan() {
        let a = args(&["--addr", "127.0.0.1:9001", "--identity", "/data/identity.key"]);
        let b = args(&["--addr=127.0.0.1:9001", "--identity=/data/identity.key"]);
        assert_eq!(a.addr, b.addr);
        assert_eq!(a.identity, b.identity);
        assert_eq!(a.addr.port(), 9001);
    }

    /// Kontrol pembanding: tanpa ini, "kedua bentuk sama" juga lulus kalau KEDUANYA
    /// diabaikan dan sama-sama jatuh ke bawaan.
    #[test]
    fn bawaan_berbeda_dari_yang_disebut() {
        assert_eq!(args(&[]).addr.port(), 3041);
        assert_ne!(args(&["--addr=127.0.0.1:9001"]).addr.port(), 3041);
    }

    /// Runtime dir lahir dari letak identity — `streams.json` dicari di sana, jadi
    /// `--identity` yang tak terbaca memindahkan config yang dibaca daemon tanpa
    /// menyentuh satu pun pesan galat.
    #[test]
    fn runtime_dir_ikut_letak_identity() {
        assert_eq!(
            args(&["--identity=/data/identity.key"]).runtime_dir(),
            PathBuf::from("/data")
        );
    }
}
