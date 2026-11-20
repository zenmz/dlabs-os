//! Fifth pipe: gated byte-stream tunnel (`STREAM_ALPN`), its own crate so `terowongand` ships it without the rest of the kernel.
//! Config lives in its own `streams.json` (Laravel rewrites `config.json`); every gate is destination-side and fail-closed.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iroh::EndpointId;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tracing::{info, warn};

pub const STREAM_ALPN: &[u8] = b"dlabsos/p2p/stream/1";

/// Matches `BLOB_DIAL_TIMEOUT`.
const DIAL_TIMEOUT: Duration = Duration::from_secs(15);
/// An idle handshake would hold a connection-cap slot without using it.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_TUNNEL_NAME_LEN: usize = 64;
const DEFAULT_MAX_CONNECTIONS: i64 = 32;
const REFUSALS_KEPT: usize = 16;
const BUF: usize = 16 * 1024;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// What the tunnel needs from its host process; kept narrow so `terowongand` stays minimal.
pub trait Host: Clone + Send + Sync + 'static {
    fn endpoint(&self) -> &iroh::Endpoint;
    fn streams(&self) -> &Arc<StreamState>;

    /// Contact gate; an `Err` reason is recorded in `tolakan_terakhir`.
    /// Not an independent layer (the `peers` list is): revoking a contact revokes its tunnels.
    /// A build without a contact directory may always return `Ok` if it says so via [`Host::layers`].
    fn contact_gate(&self, from: &str) -> impl Future<Output = Result<(), String>> + Send;

    /// Marks the peer alive; a no-op in tunnel-only builds.
    fn note_alive(&self, from: &str) -> impl Future<Output = ()> + Send;

    /// Gate layers active in this process, reported in `GET /streams` so builds with different gates are distinguishable.
    fn layers(&self) -> &'static [&'static str];
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct StreamConfig {
    /// What peers may reach on this machine.
    #[serde(default)]
    pub expose: Vec<Expose>,
    /// Local listeners that relay connections to another machine.
    #[serde(default)]
    pub forward: Vec<Forward>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Expose {
    pub nama: String,
    /// Must be loopback.
    pub addr: String,
    /// Allowed peer pubkeys; empty means no peer.
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default)]
    pub max_koneksi: Option<i64>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Forward {
    pub nama: String,
    pub peer: String,
    /// Must be loopback so the tunnel entrance never opens to the LAN.
    pub listen: String,
}

#[derive(Serialize, Clone)]
pub struct Defect {
    pub sisi: &'static str,
    pub nama: String,
    pub reason: String,
}

#[derive(Serialize, Clone)]
pub struct Refusal {
    pub waktu_ms: i64,
    pub peer: String,
    pub nama: String,
    pub reason: String,
}

#[derive(Default)]
pub struct Stat {
    pub hidup: AtomicI64,
    pub total: AtomicU64,
    pub byte_ke_tujuan: AtomicU64,
    pub byte_dari_tujuan: AtomicU64,
}

pub struct StreamState {
    /// Only entries that passed validation; failures are in `cacat`.
    pub cfg: StreamConfig,
    pub cacat: Vec<Defect>,
    pub stat_expose: HashMap<String, Arc<Stat>>,
    pub stat_forward: HashMap<String, Arc<Stat>>,
    pub tolakan: Mutex<VecDeque<Refusal>>,
    /// Reported so an unreadable config is distinguishable from an empty one.
    pub sumber: String,
}

impl StreamState {
    /// Loads and filters; a missing file means no tunnels (normal), an unreadable one is reported.
    pub fn load(path: &Path) -> Self {
        let sumber = path.display().to_string();
        let mut cacat = Vec::new();
        let mentah: StreamConfig = match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(c) => c,
                Err(e) => {
                    cacat.push(Defect {
                        sisi: "berkas",
                        nama: sumber.clone(),
                        reason: format!("unparseable: {e}"),
                    });
                    StreamConfig::default()
                }
            },
            Err(_) => StreamConfig::default(),
        };

        let mut expose: Vec<Expose> = Vec::new();
        for e in mentah.expose {
            if let Err(reason) = check_expose(&e, &expose) {
                cacat.push(Defect { sisi: "expose", nama: e.nama.clone(), reason });
                continue;
            }
            expose.push(e);
        }
        let mut forward: Vec<Forward> = Vec::new();
        for f in mentah.forward {
            if let Err(reason) = check_forward(&f, &forward) {
                cacat.push(Defect { sisi: "forward", nama: f.nama.clone(), reason });
                continue;
            }
            forward.push(f);
        }

        let stat_expose = expose
            .iter()
            .map(|e| (e.nama.clone(), Arc::new(Stat::default())))
            .collect();
        let stat_forward = forward
            .iter()
            .map(|f| (f.nama.clone(), Arc::new(Stat::default())))
            .collect();

        for c in &cacat {
            warn!(sisi = c.sisi, nama = %c.nama, reason = %c.reason, "tunnel entry REJECTED");
        }
        info!(
            expose = expose.len(),
            forward = forward.len(),
            ditolak = cacat.len(),
            "tunnel config loaded"
        );

        Self {
            cfg: StreamConfig { expose, forward },
            cacat,
            stat_expose,
            stat_forward,
            tolakan: Mutex::new(VecDeque::new()),
            sumber,
        }
    }

    async fn refuse(&self, peer: &str, nama: &str, reason: String) {
        warn!(peer, nama, reason = %reason, "tunnel: connection refused");
        let mut ring = self.tolakan.lock().await;
        if ring.len() == REFUSALS_KEPT {
            ring.pop_front();
        }
        ring.push_back(Refusal {
            waktu_ms: now_ms(),
            peer: peer.to_string(),
            nama: nama.to_string(),
            reason,
        });
    }
}

/// Loopback is enforced here: a single `0.0.0.0` would expose the destination's whole LAN.
fn loopback_addr(s: &str) -> Result<SocketAddr, String> {
    let addr: SocketAddr = s.parse().map_err(|_| format!("address {s:?} unreadable"))?;
    if !addr.ip().is_loopback() {
        return Err(format!("address {s:?} is not loopback"));
    }
    Ok(addr)
}

fn check_name(nama: &str) -> Result<(), String> {
    if nama.is_empty() || nama.len() > MAX_TUNNEL_NAME_LEN {
        return Err(format!("name must be 1..{MAX_TUNNEL_NAME_LEN} characters"));
    }
    if !nama
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("name may only contain [A-Za-z0-9_-]".into());
    }
    Ok(())
}

fn check_expose(e: &Expose, existing: &[Expose]) -> Result<(), String> {
    check_name(&e.nama)?;
    if existing.iter().any(|x| x.nama == e.nama) {
        return Err("duplicate name".into());
    }
    loopback_addr(&e.addr)?;
    if e.peers.is_empty() {
        return Err("peers list is empty — nobody may reach it".into());
    }
    for p in &e.peers {
        p.parse::<EndpointId>()
            .map_err(|_| format!("peer {p:?} is not an endpoint id"))?;
    }
    Ok(())
}

fn check_forward(f: &Forward, existing: &[Forward]) -> Result<(), String> {
    check_name(&f.nama)?;
    if existing.iter().any(|x| x.nama == f.nama) {
        return Err("nama kembar".into());
    }
    let listen = loopback_addr(&f.listen)?;
    if existing
        .iter()
        .any(|x| x.listen.parse::<SocketAddr>().ok() == Some(listen))
    {
        return Err("listen already used by another entry".into());
    }
    f.peer
        .parse::<EndpointId>()
        .map_err(|_| format!("peer {:?} is not an endpoint id", f.peer))?;
    Ok(())
}

#[derive(Clone)]
pub struct StreamProto<H: Host> {
    pub host: H,
}

impl<H: Host> std::fmt::Debug for StreamProto<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamProto").finish_non_exhaustive()
    }
}

impl<H: Host> iroh::protocol::ProtocolHandler for StreamProto<H> {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        self.host.note_alive(&from).await;
        let st = self.host.streams().clone();

        // Gates are checked per stream, not per connection: config can change in between and the cap is per stream.
        while let Ok((send, recv)) = conn.accept_bi().await {
            let host = self.host.clone();
            let st = st.clone();
            let from = from.clone();
            tokio::spawn(async move {
                if let Err(e) = serve(host, st, from, send, recv).await {
                    warn!(error = %e, "tunnel: stream ended with error");
                }
            });
        }
        Ok(())
    }
}

async fn serve<H: Host>(
    host: H,
    st: Arc<StreamState>,
    from: String,
    mut send: iroh::endpoint::SendStream,
    mut recv: iroh::endpoint::RecvStream,
) -> anyhow::Result<()> {
    let nama = match tokio::time::timeout(HANDSHAKE_TIMEOUT, read_name(&mut recv)).await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => return Err(e),
        Err(_) => anyhow::bail!("handshake did not finish within {DIAL_TIMEOUT:?}"),
    };

    let Some(entri) = st.cfg.expose.iter().find(|e| e.nama == nama).cloned() else {
        st.refuse(&from, &nama, "name not exposed".into()).await;
        return refuse(&mut send, "nama tak di-expose").await;
    };
    if !entri.peers.iter().any(|p| *p == from) {
        st.refuse(&from, &nama, "peer not in list".into()).await;
        return refuse(&mut send, "peer tak ada di daftar").await;
    }
    if let Err(reason) = host.contact_gate(&from).await {
        st.refuse(&from, &nama, reason.clone()).await;
        return refuse(&mut send, &reason).await;
    }

    let stat = st
        .stat_expose
        .get(&nama)
        .cloned()
        .unwrap_or_else(|| Arc::new(Stat::default()));
    let plafon = entri.max_koneksi.unwrap_or(DEFAULT_MAX_CONNECTIONS);
    // Increment before checking: read-then-increment lets N concurrent streams all pass.
    if stat.hidup.fetch_add(1, Ordering::SeqCst) + 1 > plafon {
        stat.hidup.fetch_sub(1, Ordering::SeqCst);
        st.refuse(&from, &nama, format!("cap of {plafon} connections is full")).await;
        return refuse(&mut send, "plafon koneksi penuh").await;
    }
    let _slot = LiveSlot(stat.clone());

    let addr = entri.addr.clone();
    let tcp = match tokio::time::timeout(DIAL_TIMEOUT, TcpStream::connect(&addr)).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            st.refuse(&from, &nama, format!("destination refused: {e}")).await;
            return refuse(&mut send, "tujuan tak bisa dihubungi").await;
        }
        Err(_) => {
            st.refuse(&from, &nama, "destination did not answer".into()).await;
            return refuse(&mut send, "tujuan tak bisa dihubungi").await;
        }
    };

    send.write_all(&[1u8]).await?;
    stat.total.fetch_add(1, Ordering::Relaxed);
    info!(peer = %from, nama = %nama, addr = %addr, "tunnel: stream opened");

    let (tcp_r, tcp_w) = tcp.into_split();
    pipe(recv, tcp_w, tcp_r, send, &stat.byte_ke_tujuan, &stat.byte_dari_tujuan).await;
    Ok(())
}

/// Guard that always decrements the live counter, since `serve` has many exit paths.
struct LiveSlot(Arc<Stat>);
impl Drop for LiveSlot {
    fn drop(&mut self) {
        self.0.hidup.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn read_name(recv: &mut iroh::endpoint::RecvStream) -> anyhow::Result<String> {
    let mut len = [0u8; 1];
    recv.read_exact(&mut len).await?;
    let n = len[0] as usize;
    if n == 0 || n > MAX_TUNNEL_NAME_LEN {
        anyhow::bail!("name length {n} out of range");
    }
    let mut buf = vec![0u8; n];
    recv.read_exact(&mut buf).await?;
    Ok(String::from_utf8(buf)?)
}

/// Replies with the refusal reason instead of dropping the connection silently.
async fn refuse(send: &mut iroh::endpoint::SendStream, reason: &str) -> anyhow::Result<()> {
    let b = reason.as_bytes();
    send.write_all(&[0u8, b.len().min(255) as u8]).await?;
    send.write_all(&b[..b.len().min(255)]).await?;
    let _ = send.finish();
    Ok(())
}

pub fn spawn_forwarders<H: Host>(host: H) {
    for f in host.streams().cfg.forward.clone() {
        let host = host.clone();
        tokio::spawn(async move {
            let listener = match TcpListener::bind(&f.listen).await {
                Ok(l) => l,
                Err(e) => {
                    warn!(nama = %f.nama, listen = %f.listen, error = %e,
                        "tunnel: listener FAILED to start — this port will not answer");
                    return;
                }
            };
            info!(nama = %f.nama, listen = %f.listen, peer = %f.peer, "tunnel: listener ready");
            loop {
                let Ok((tcp, _)) = listener.accept().await else { continue };
                let host = host.clone();
                let f = f.clone();
                tokio::spawn(async move {
                    if let Err(e) = forward_conn(host, f.clone(), tcp).await {
                        warn!(nama = %f.nama, error = %e, "tunnel: forwarding failed");
                    }
                });
            }
        });
    }
}

async fn forward_conn<H: Host>(host: H, f: Forward, tcp: TcpStream) -> anyhow::Result<()> {
    let peer: EndpointId = f.peer.parse().map_err(|_| anyhow::anyhow!("peer invalid"))?;
    let conn = tokio::time::timeout(DIAL_TIMEOUT, host.endpoint().connect(peer, STREAM_ALPN))
        .await
        .map_err(|_| anyhow::anyhow!("dial peer exceeded {DIAL_TIMEOUT:?}"))??;
    let (mut send, mut recv) = conn.open_bi().await?;

    let nama = f.nama.as_bytes();
    send.write_all(&[nama.len() as u8]).await?;
    send.write_all(nama).await?;

    let mut status = [0u8; 1];
    tokio::time::timeout(HANDSHAKE_TIMEOUT, recv.read_exact(&mut status))
        .await
        .map_err(|_| anyhow::anyhow!("destination did not answer the handshake"))??;
    if status[0] != 1 {
        let mut len = [0u8; 1];
        let reason = match recv.read_exact(&mut len).await {
            Ok(()) => {
                let mut buf = vec![0u8; len[0] as usize];
                recv.read_exact(&mut buf).await.ok();
                String::from_utf8_lossy(&buf).to_string()
            }
            Err(_) => "(no reason)".into(),
        };
        anyhow::bail!("rejected by destination: {reason}");
    }

    let stat = host
        .streams()
        .stat_forward
        .get(&f.nama)
        .cloned()
        .unwrap_or_else(|| Arc::new(Stat::default()));
    stat.total.fetch_add(1, Ordering::Relaxed);
    stat.hidup.fetch_add(1, Ordering::SeqCst);
    let _slot = LiveSlot(stat.clone());

    let (tcp_r, tcp_w) = tcp.into_split();
    pipe(recv, tcp_w, tcp_r, send, &stat.byte_dari_tujuan, &stat.byte_ke_tujuan).await;
    Ok(())
}

/// Copies both directions concurrently; one side reaching EOF must not close the other (SSE requests end while responses stream for hours).
async fn pipe<R1, W1, R2, W2>(
    r1: R1,
    w1: W1,
    r2: R2,
    w2: W2,
    count1: &AtomicU64,
    count2: &AtomicU64,
) where
    R1: AsyncRead + Unpin,
    W1: AsyncWrite + Unpin,
    R2: AsyncRead + Unpin,
    W2: AsyncWrite + Unpin,
{
    let a = copy_stream(r1, w1, count1);
    let b = copy_stream(r2, w2, count2);
    tokio::join!(a, b);
}

async fn copy_stream<R, W>(mut src: R, mut dst: W, count: &AtomicU64)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; BUF];
    loop {
        match src.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                count.fetch_add(n as u64, Ordering::Relaxed);
                if dst.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = dst.shutdown().await;
}

/// Body of `GET /streams`, including rejected config entries; plain JSON so each binary keeps its own router.
pub async fn status<H: Host>(host: &H) -> serde_json::Value {
    let st = host.streams().clone();
    let expose: Vec<_> = st
        .cfg
        .expose
        .iter()
        .map(|e| {
            let s = st.stat_expose.get(&e.nama);
            json!({
                "nama": e.nama,
                "addr": e.addr,
                "peers": e.peers.len(),
                "max_koneksi": e.max_koneksi.unwrap_or(DEFAULT_MAX_CONNECTIONS),
                "hidup": s.map(|s| s.hidup.load(Ordering::Relaxed)).unwrap_or(0),
                "total": s.map(|s| s.total.load(Ordering::Relaxed)).unwrap_or(0),
                "byte_ke_tujuan": s.map(|s| s.byte_ke_tujuan.load(Ordering::Relaxed)).unwrap_or(0),
                "byte_dari_tujuan": s.map(|s| s.byte_dari_tujuan.load(Ordering::Relaxed)).unwrap_or(0),
            })
        })
        .collect();
    let forward: Vec<_> = st
        .cfg
        .forward
        .iter()
        .map(|f| {
            let s = st.stat_forward.get(&f.nama);
            json!({
                "nama": f.nama,
                "listen": f.listen,
                "peer": f.peer,
                "hidup": s.map(|s| s.hidup.load(Ordering::Relaxed)).unwrap_or(0),
                "total": s.map(|s| s.total.load(Ordering::Relaxed)).unwrap_or(0),
                "byte_ke_tujuan": s.map(|s| s.byte_ke_tujuan.load(Ordering::Relaxed)).unwrap_or(0),
                "byte_dari_tujuan": s.map(|s| s.byte_dari_tujuan.load(Ordering::Relaxed)).unwrap_or(0),
            })
        })
        .collect();
    let tolakan: Vec<_> = st.tolakan.lock().await.iter().cloned().collect();
    json!({
        "sumber": st.sumber,
        "lapisan": host.layers(),
        "expose": expose,
        "forward": forward,
        "ditolak_saat_muat": st.cacat,
        "tolakan_terakhir": tolakan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real key: `EndpointId` is a curve point, so made-up hex of the right length is rejected.
    fn peer() -> String {
        iroh::SecretKey::generate().public().to_string()
    }

    fn expose(nama: &str, addr: &str, peers: &[&str]) -> Expose {
        Expose {
            nama: nama.into(),
            addr: addr.into(),
            peers: peers.iter().map(|s| s.to_string()).collect(),
            max_koneksi: None,
        }
    }

    #[test]
    fn non_loopback_addr_is_rejected() {
        let p = peer();
        assert!(check_expose(&expose("panel", "0.0.0.0:3033", &[&p]), &[]).is_err());
        assert!(check_expose(&expose("panel", "192.168.1.10:3033", &[&p]), &[]).is_err());
        assert!(check_expose(&expose("panel", "127.0.0.1:3033", &[&p]), &[]).is_ok());
    }

    /// An empty list means zero peers, never all peers.
    #[test]
    fn empty_peers_does_not_mean_all() {
        let e = expose("panel", "127.0.0.1:3033", &[]);
        assert!(check_expose(&e, &[]).is_err());
    }

    #[test]
    fn non_endpoint_id_peer_is_rejected() {
        let e = expose("panel", "127.0.0.1:3033", &["not-hex"]);
        assert!(check_expose(&e, &[]).is_err());
    }

    #[test]
    fn duplicate_name_and_listen_are_rejected() {
        let p = peer();
        let existing = vec![expose("panel", "127.0.0.1:3033", &[&p])];
        assert!(check_expose(&expose("panel", "127.0.0.1:3034", &[&p]), &existing).is_err());

        let f1 = Forward { nama: "a".into(), peer: p.clone(), listen: "127.0.0.1:13033".into() };
        let f2 = Forward { nama: "b".into(), peer: p.clone(), listen: "127.0.0.1:13033".into() };
        assert!(check_forward(&f1, &[]).is_ok());
        assert!(check_forward(&f2, &[f1]).is_err());
    }

    /// A bad entry must not drop its healthy neighbour, and must be recorded.
    #[test]
    fn bad_entry_is_reported_and_healthy_one_stays() {
        let dir = std::env::temp_dir().join(format!("p2p-stream-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streams.json");
        let p = peer();
        std::fs::write(
            &path,
            format!(
                r#"{{"expose":[
                    {{"nama":"bad","addr":"0.0.0.0:1","peers":["{p}"]}},
                    {{"nama":"good","addr":"127.0.0.1:3033","peers":["{p}"]}}
                ]}}"#
            ),
        )
        .unwrap();

        let st = StreamState::load(&path);
        assert_eq!(st.cfg.expose.len(), 1);
        assert_eq!(st.cfg.expose[0].nama, "good");
        assert_eq!(st.cacat.len(), 1);
        assert_eq!(st.cacat[0].nama, "bad");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A corrupt file is not an empty file; only the former is an error.
    #[test]
    fn corrupt_file_is_reported() {
        let dir = std::env::temp_dir().join(format!("p2p-stream-corrupt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streams.json");
        std::fs::write(&path, "{ not json").unwrap();

        let st = StreamState::load(&path);
        assert!(st.cfg.expose.is_empty());
        assert_eq!(st.cacat.len(), 1, "a corrupt file must be recorded as a defect");
        assert_eq!(st.cacat[0].sisi, "berkas");
        std::fs::remove_dir_all(&dir).ok();
    }
}
