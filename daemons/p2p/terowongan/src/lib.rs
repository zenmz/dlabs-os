//! Pipa kelima: terowongan byte-stream berpagar (`STREAM_ALPN`).
//!
//! # Kenapa ia crate sendiri
//!
//! Runner jauh (`plugins/DMigrasi/docs/19-runner-jauh.md`) menaruh data plane di
//! mesin lain, dan yang dibutuhkannya dari kernel P2P cuma pipa INI. Membawa `p2pd`
//! utuh ke sana berarti membawa mailbox, doc, feed, blob, custody, CA, dan kontak ke
//! mesin yang memegang kredensial database produksi — beserta seluruh permukaan
//! gagalnya. Karena itu ada biner kedua (`terowongand`) yang cuma memuat crate ini.
//!
//! Dua biner, SATU kode. Bukan salinan: yang menyimpang antara dua salinan di sini
//! adalah PAGARNYA, dan pagar yang berbeda di dua build dengan `/streams` yang terbaca
//! sama persis adalah bentuk terburuknya.
//!
//! Yang membedakan keduanya cuma implementasi [`Inang`], dan perbedaan itu **dilaporkan**
//! lewat [`Inang::lapisan`] — lihat catatannya di sana.
//!
//! Empat pipa lain memindahkan PESAN; pipa ini memindahkan BYTE apa adanya, dua arah,
//! tanpa menafsirkan satu pun di antaranya. Ia lahir karena panel yang mengawasi daemon
//! di mesin lain butuh HTTP + SSE/WS per detik, dan tak satu pun pipa lain bisa
//! membawanya: `topic` menolak muatan di atas batas frame gossip, `mailbox` satu arah
//! at-least-once tanpa stream, dan CRDT/feed adalah state bersama — bukan sambungan.
//!
//! Kernel tetap buta domain: yang diketahuinya cuma "port ini boleh dijangkau peer itu".
//!
//! # Kenapa confignya berkas SENDIRI (`streams.json`), bukan `config.json`
//!
//! `config.json` ditulis ulang Laravel (`P2pService::writeDaemonConfig()`) dengan daftar
//! kunci yang tetap tiap kali nickname/relay/CA berubah. Field terowongan yang ditaruh di
//! sana akan lenyap pada penulisan berikutnya — tanpa galat, tanpa jejak, dan gejalanya
//! muncul jauh kemudian sebagai "panel tiba-tiba tak bisa menghubungi daemon". Berkas
//! terpisah juga cocok dengan pemiliknya: terowongan adalah setelan pemasangan mesin,
//! bukan preferensi pengguna.
//!
//! # Yang menjaga ia tak jadi pivot
//!
//! Terowongan tanpa pagar mengubah tiap peer jadi jalan masuk ke seluruh LAN mesin
//! tujuan. Karena itu pagarnya di SISI TUJUAN dan semuanya fail-closed: hanya alamat
//! loopback yang boleh di-expose, hanya nama yang terdaftar, dan hanya peer yang disebut
//! satu per satu — daftar kosong berarti NOL peer, bukan semua. Entri config yang tak
//! lolos pemeriksaan **ditolak dan dilaporkan** di `GET /streams`, bukan dibuang diam-diam:
//! config yang setengah berlaku terbaca persis seperti config yang berlaku penuh.
//!
//! Yang menahan seluruh beban adalah daftar `peers`. Gerbang kontak yang menyertainya
//! BUKAN lapisan kedua yang berdiri sendiri, dan jangan dibaca begitu: jembatan mDNS
//! (`tasks::spawn_mdns_bridge`) menjadikan tetangga LAN kontak dikenal dengan sendirinya,
//! jadi di jaringan yang sama ia nyaris selalu terpenuhi. Gunanya satu dan sempit —
//! mencabut kontak ikut mencabut terowongan, tanpa perlu menyunting dua tempat.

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

/// Sejajar `BLOB_DIAL_TIMEOUT`: peer mati harus terasa dalam belasan detik, bukan
/// menggantung sampai lapisan di atasnya menyerah sendiri.
const DIAL_TIMEOUT: Duration = Duration::from_secs(15);
/// Jabat tangan (nama tujuan + jawabannya) tak boleh menggantung: koneksi yang diam
/// sesudah membuka stream memakan slot plafon tanpa pernah memakainya.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_NAMA: usize = 64;
const DEFAULT_MAX_KONEKSI: i64 = 32;
const TOLAKAN_DISIMPAN: usize = 16;
const BUF: usize = 16 * 1024;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ── Inang ─────────────────────────────────────────────────────────────────────────────

/// Yang dibutuhkan terowongan dari proses yang memuatnya — dan tak lebih dari itu.
///
/// Sengaja sesempit ini: tiap metode yang ditambahkan di sini adalah satu hal lagi yang
/// harus dipunyai `terowongand`, dan `terowongand` ada justru supaya mesin jauh tak perlu
/// memilikinya.
pub trait Inang: Clone + Send + Sync + 'static {
    fn endpoint(&self) -> &iroh::Endpoint;
    fn streams(&self) -> &Arc<StreamState>;

    /// Gerbang kontak. `Ok` = lolos, `Err(alasan)` = ditolak, dan alasannya MASUK ke
    /// `tolakan_terakhir` supaya yang memasang tak menebak.
    ///
    /// Ia bukan lapisan kedua yang berdiri sendiri — yang menahan beban adalah daftar
    /// `peers`. Gunanya satu dan sempit: mencabut kontak ikut mencabut terowongan.
    /// Karena itu build yang tak punya direktori kontak sah menjawab `Ok` selalu, ASAL
    /// ia menyatakannya lewat [`Inang::lapisan`].
    fn gerbang_kontak(&self, from: &str) -> impl Future<Output = Result<(), String>> + Send;

    /// Catat peer sebagai hidup. Pembukuan presence milik kernel; build terowongan-saja
    /// tak punya siapa pun yang membacanya, jadi di sana ia tak melakukan apa-apa.
    fn tandai_hidup(&self, from: &str) -> impl Future<Output = ()> + Send;

    /// Lapisan pagar yang BERLAKU di proses ini, dilaporkan apa adanya di `GET /streams`
    /// dan dicetak saat menyala.
    ///
    /// Ia ada karena dua biner memakai kode yang sama dengan pagar yang **tidak** sama:
    /// `p2pd` punya direktori kontak, `terowongand` tidak. Tanpa field ini, `/streams`
    /// keduanya terbaca identik — dan "pagar yang hilang" tak bisa dibedakan dari "pagar
    /// yang lolos".
    fn lapisan(&self) -> &'static [&'static str];
}

// ── Config ────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize, Serialize, Clone, Default)]
pub struct StreamConfig {
    /// Yang BOLEH dijangkau peer di mesin ini.
    #[serde(default)]
    pub expose: Vec<Expose>,
    /// Listener lokal yang menyalurkan koneksi ke mesin lain.
    #[serde(default)]
    pub forward: Vec<Forward>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Expose {
    pub nama: String,
    /// Wajib loopback — lihat catatan modul.
    pub addr: String,
    /// Pubkey peer yang boleh. Kosong = nol peer.
    #[serde(default)]
    pub peers: Vec<String>,
    #[serde(default)]
    pub max_koneksi: Option<i64>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Forward {
    pub nama: String,
    pub peer: String,
    /// Wajib loopback: pintu masuk terowongan tak boleh terbuka ke LAN mesin ini.
    pub listen: String,
}

#[derive(Serialize, Clone)]
pub struct Cacat {
    pub sisi: &'static str,
    pub nama: String,
    pub alasan: String,
}

#[derive(Serialize, Clone)]
pub struct Tolakan {
    pub waktu_ms: i64,
    pub peer: String,
    pub nama: String,
    pub alasan: String,
}

#[derive(Default)]
pub struct Stat {
    pub hidup: AtomicI64,
    pub total: AtomicU64,
    pub byte_ke_tujuan: AtomicU64,
    pub byte_dari_tujuan: AtomicU64,
}

pub struct StreamState {
    /// Hanya entri yang LOLOS pemeriksaan. Yang gagal ada di `cacat`.
    pub cfg: StreamConfig,
    pub cacat: Vec<Cacat>,
    pub stat_expose: HashMap<String, Arc<Stat>>,
    pub stat_forward: HashMap<String, Arc<Stat>>,
    pub tolakan: Mutex<VecDeque<Tolakan>>,
    /// Dilaporkan apa adanya supaya "config tak terbaca" bisa dibedakan dari "config
    /// kosong" — keduanya menghasilkan nol terowongan dan hanya satu yang salah.
    pub sumber: String,
}

impl StreamState {
    /// Muat + saring. Berkas tak ada = terowongan mati, dan itu keadaan normal untuk
    /// pemasangan satu mesin; yang TIDAK normal adalah berkas ada tapi tak terbaca.
    pub fn load(path: &Path) -> Self {
        let sumber = path.display().to_string();
        let mut cacat = Vec::new();
        let mentah: StreamConfig = match std::fs::read(path) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(c) => c,
                Err(e) => {
                    cacat.push(Cacat {
                        sisi: "berkas",
                        nama: sumber.clone(),
                        alasan: format!("tak terurai: {e}"),
                    });
                    StreamConfig::default()
                }
            },
            Err(_) => StreamConfig::default(),
        };

        let mut expose: Vec<Expose> = Vec::new();
        for e in mentah.expose {
            if let Err(alasan) = periksa_expose(&e, &expose) {
                cacat.push(Cacat { sisi: "expose", nama: e.nama.clone(), alasan });
                continue;
            }
            expose.push(e);
        }
        let mut forward: Vec<Forward> = Vec::new();
        for f in mentah.forward {
            if let Err(alasan) = periksa_forward(&f, &forward) {
                cacat.push(Cacat { sisi: "forward", nama: f.nama.clone(), alasan });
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
            warn!(sisi = c.sisi, nama = %c.nama, alasan = %c.alasan, "entri terowongan DITOLAK");
        }
        info!(
            expose = expose.len(),
            forward = forward.len(),
            ditolak = cacat.len(),
            "config terowongan dimuat"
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

    async fn tolak(&self, peer: &str, nama: &str, alasan: String) {
        warn!(peer, nama, alasan = %alasan, "terowongan: koneksi ditolak");
        let mut ring = self.tolakan.lock().await;
        if ring.len() == TOLAKAN_DISIMPAN {
            ring.pop_front();
        }
        ring.push_back(Tolakan {
            waktu_ms: now_ms(),
            peer: peer.to_string(),
            nama: nama.to_string(),
            alasan,
        });
    }
}

/// Loopback ditegakkan di sini, bukan dipercayakan pada yang menulis config: satu
/// `0.0.0.0` yang lolos mengubah terowongan jadi jalan masuk ke seluruh LAN mesin tujuan.
fn alamat_loopback(s: &str) -> Result<SocketAddr, String> {
    let addr: SocketAddr = s.parse().map_err(|_| format!("alamat {s:?} tak terbaca"))?;
    if !addr.ip().is_loopback() {
        return Err(format!("alamat {s:?} bukan loopback"));
    }
    Ok(addr)
}

fn periksa_nama(nama: &str) -> Result<(), String> {
    if nama.is_empty() || nama.len() > MAX_NAMA {
        return Err(format!("nama harus 1..{MAX_NAMA} karakter"));
    }
    if !nama
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("nama hanya boleh [A-Za-z0-9_-]".into());
    }
    Ok(())
}

fn periksa_expose(e: &Expose, sudah: &[Expose]) -> Result<(), String> {
    periksa_nama(&e.nama)?;
    if sudah.iter().any(|x| x.nama == e.nama) {
        return Err("nama kembar".into());
    }
    alamat_loopback(&e.addr)?;
    if e.peers.is_empty() {
        return Err("daftar peers kosong — tak ada yang boleh menjangkaunya".into());
    }
    for p in &e.peers {
        p.parse::<EndpointId>()
            .map_err(|_| format!("peer {p:?} bukan endpoint id"))?;
    }
    Ok(())
}

fn periksa_forward(f: &Forward, sudah: &[Forward]) -> Result<(), String> {
    periksa_nama(&f.nama)?;
    if sudah.iter().any(|x| x.nama == f.nama) {
        return Err("nama kembar".into());
    }
    let listen = alamat_loopback(&f.listen)?;
    if sudah
        .iter()
        .any(|x| x.listen.parse::<SocketAddr>().ok() == Some(listen))
    {
        return Err("listen dipakai entri lain".into());
    }
    f.peer
        .parse::<EndpointId>()
        .map_err(|_| format!("peer {:?} bukan endpoint id", f.peer))?;
    Ok(())
}

// ── Sisi tujuan: menerima koneksi peer ────────────────────────────────────────────────

#[derive(Clone)]
pub struct StreamProto<H: Inang> {
    pub inang: H,
}

impl<H: Inang> std::fmt::Debug for StreamProto<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamProto").finish_non_exhaustive()
    }
}

impl<H: Inang> iroh::protocol::ProtocolHandler for StreamProto<H> {
    async fn accept(
        &self,
        conn: iroh::endpoint::Connection,
    ) -> Result<(), iroh::protocol::AcceptError> {
        let from = conn.remote_id().to_string();
        self.inang.tandai_hidup(&from).await;
        let st = self.inang.streams().clone();

        // Satu koneksi QUIC boleh membawa banyak stream — tiap koneksi TCP di sisi panel
        // jadi satu stream di sini. Gerbangnya diperiksa PER STREAM, bukan sekali per
        // koneksi: config bisa berubah di antara keduanya, dan plafon dihitung per stream.
        while let Ok((send, recv)) = conn.accept_bi().await {
            let inang = self.inang.clone();
            let st = st.clone();
            let from = from.clone();
            tokio::spawn(async move {
                if let Err(e) = layani(inang, st, from, send, recv).await {
                    warn!(error = %e, "terowongan: stream berakhir dengan galat");
                }
            });
        }
        Ok(())
    }
}

async fn layani<H: Inang>(
    inang: H,
    st: Arc<StreamState>,
    from: String,
    mut send: iroh::endpoint::SendStream,
    mut recv: iroh::endpoint::RecvStream,
) -> anyhow::Result<()> {
    let nama = match tokio::time::timeout(HANDSHAKE_TIMEOUT, baca_nama(&mut recv)).await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => return Err(e),
        Err(_) => anyhow::bail!("jabat tangan tak selesai dalam {DIAL_TIMEOUT:?}"),
    };

    let Some(entri) = st.cfg.expose.iter().find(|e| e.nama == nama).cloned() else {
        st.tolak(&from, &nama, "nama tak di-expose".into()).await;
        return tolak(&mut send, "nama tak di-expose").await;
    };
    if !entri.peers.iter().any(|p| *p == from) {
        st.tolak(&from, &nama, "peer tak ada di daftar".into()).await;
        return tolak(&mut send, "peer tak ada di daftar").await;
    }
    // Daftar peers sudah menyebut orangnya satu per satu; gerbang kontak tetap dipasang
    // supaya mencabut kontak = mencabut terowongan, tanpa perlu menyunting dua tempat.
    // Build yang tak punya direktori kontak melewatinya — dan MENYATAKANNYA di
    // `lapisan`, lihat `Inang::gerbang_kontak`.
    if let Err(alasan) = inang.gerbang_kontak(&from).await {
        st.tolak(&from, &nama, alasan.clone()).await;
        return tolak(&mut send, &alasan).await;
    }

    let stat = st
        .stat_expose
        .get(&nama)
        .cloned()
        .unwrap_or_else(|| Arc::new(Stat::default()));
    let plafon = entri.max_koneksi.unwrap_or(DEFAULT_MAX_KONEKSI);
    // Naikkan DULU baru periksa: membaca lalu menaikkan membuat N stream serentak
    // sama-sama membaca angka di bawah plafon dan semuanya lolos.
    if stat.hidup.fetch_add(1, Ordering::SeqCst) + 1 > plafon {
        stat.hidup.fetch_sub(1, Ordering::SeqCst);
        st.tolak(&from, &nama, format!("plafon {plafon} koneksi penuh")).await;
        return tolak(&mut send, "plafon koneksi penuh").await;
    }
    let _slot = SlotHidup(stat.clone());

    let addr = entri.addr.clone();
    let tcp = match tokio::time::timeout(DIAL_TIMEOUT, TcpStream::connect(&addr)).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => {
            st.tolak(&from, &nama, format!("tujuan menolak: {e}")).await;
            return tolak(&mut send, "tujuan tak bisa dihubungi").await;
        }
        Err(_) => {
            st.tolak(&from, &nama, "tujuan tak menjawab".into()).await;
            return tolak(&mut send, "tujuan tak bisa dihubungi").await;
        }
    };

    send.write_all(&[1u8]).await?;
    stat.total.fetch_add(1, Ordering::Relaxed);
    info!(peer = %from, nama = %nama, addr = %addr, "terowongan: stream dibuka");

    let (tcp_r, tcp_w) = tcp.into_split();
    pipa(recv, tcp_w, tcp_r, send, &stat.byte_ke_tujuan, &stat.byte_dari_tujuan).await;
    Ok(())
}

/// Penurun penghitung yang tak bisa terlewat — jalur keluar fungsi `layani` ada banyak,
/// dan satu saja yang lupa menurunkannya membuat plafon merapat sendiri sampai daemon
/// di-restart, tanpa satu galat pun.
struct SlotHidup(Arc<Stat>);
impl Drop for SlotHidup {
    fn drop(&mut self) {
        self.0.hidup.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn baca_nama(recv: &mut iroh::endpoint::RecvStream) -> anyhow::Result<String> {
    let mut len = [0u8; 1];
    recv.read_exact(&mut len).await?;
    let n = len[0] as usize;
    if n == 0 || n > MAX_NAMA {
        anyhow::bail!("panjang nama {n} di luar batas");
    }
    let mut buf = vec![0u8; n];
    recv.read_exact(&mut buf).await?;
    Ok(String::from_utf8(buf)?)
}

/// Penolakan dijawab dengan ALASANNYA, bukan koneksi yang putus begitu saja: gerbang yang
/// menolak tanpa kata sama persis rasanya dengan jaringan yang mati, dan yang memasang
/// akan mencari sebabnya di tempat yang salah.
async fn tolak(send: &mut iroh::endpoint::SendStream, alasan: &str) -> anyhow::Result<()> {
    let b = alasan.as_bytes();
    send.write_all(&[0u8, b.len().min(255) as u8]).await?;
    send.write_all(&b[..b.len().min(255)]).await?;
    let _ = send.finish();
    Ok(())
}

// ── Sisi panel: listener lokal yang menyalurkan ke peer ───────────────────────────────

pub fn spawn_forwarders<H: Inang>(inang: H) {
    for f in inang.streams().cfg.forward.clone() {
        let inang = inang.clone();
        tokio::spawn(async move {
            let listener = match TcpListener::bind(&f.listen).await {
                Ok(l) => l,
                Err(e) => {
                    // Bukan `warn` lalu diam: listener yang tak berdiri berarti panel
                    // menyambung ke port yang tak ada, dan pesan galatnya (connection
                    // refused) sama sekali tak menyebut terowongan.
                    warn!(nama = %f.nama, listen = %f.listen, error = %e,
                        "terowongan: listener GAGAL berdiri — port ini tak akan menjawab");
                    return;
                }
            };
            info!(nama = %f.nama, listen = %f.listen, peer = %f.peer, "terowongan: listener siap");
            loop {
                let Ok((tcp, _)) = listener.accept().await else { continue };
                let inang = inang.clone();
                let f = f.clone();
                tokio::spawn(async move {
                    if let Err(e) = teruskan(inang, f.clone(), tcp).await {
                        warn!(nama = %f.nama, error = %e, "terowongan: penerusan gagal");
                    }
                });
            }
        });
    }
}

async fn teruskan<H: Inang>(inang: H, f: Forward, tcp: TcpStream) -> anyhow::Result<()> {
    let peer: EndpointId = f.peer.parse().map_err(|_| anyhow::anyhow!("peer invalid"))?;
    let conn = tokio::time::timeout(DIAL_TIMEOUT, inang.endpoint().connect(peer, STREAM_ALPN))
        .await
        .map_err(|_| anyhow::anyhow!("dial peer lewat {DIAL_TIMEOUT:?}"))??;
    let (mut send, mut recv) = conn.open_bi().await?;

    let nama = f.nama.as_bytes();
    send.write_all(&[nama.len() as u8]).await?;
    send.write_all(nama).await?;

    let mut status = [0u8; 1];
    tokio::time::timeout(HANDSHAKE_TIMEOUT, recv.read_exact(&mut status))
        .await
        .map_err(|_| anyhow::anyhow!("tujuan tak menjawab jabat tangan"))??;
    if status[0] != 1 {
        let mut len = [0u8; 1];
        let alasan = match recv.read_exact(&mut len).await {
            Ok(()) => {
                let mut buf = vec![0u8; len[0] as usize];
                recv.read_exact(&mut buf).await.ok();
                String::from_utf8_lossy(&buf).to_string()
            }
            Err(_) => "(tanpa alasan)".into(),
        };
        anyhow::bail!("ditolak sisi tujuan: {alasan}");
    }

    let stat = inang
        .streams()
        .stat_forward
        .get(&f.nama)
        .cloned()
        .unwrap_or_else(|| Arc::new(Stat::default()));
    stat.total.fetch_add(1, Ordering::Relaxed);
    stat.hidup.fetch_add(1, Ordering::SeqCst);
    let _slot = SlotHidup(stat.clone());

    let (tcp_r, tcp_w) = tcp.into_split();
    pipa(recv, tcp_w, tcp_r, send, &stat.byte_dari_tujuan, &stat.byte_ke_tujuan).await;
    Ok(())
}

// ── Penyalinan dua arah ───────────────────────────────────────────────────────────────

/// Dua arah berjalan bersamaan, dan **selesainya satu arah tidak menutup arah lain**:
/// SSE adalah sambungan yang permintaannya sudah habis sementara jawabannya mengalir
/// berjam-jam. Menutup keduanya begitu satu arah EOF akan memutus tiap stream telemetri
/// beberapa milidetik setelah dibuka.
async fn pipa<R1, W1, R2, W2>(
    r1: R1,
    w1: W1,
    r2: R2,
    w2: W2,
    hitung1: &AtomicU64,
    hitung2: &AtomicU64,
) where
    R1: AsyncRead + Unpin,
    W1: AsyncWrite + Unpin,
    R2: AsyncRead + Unpin,
    W2: AsyncWrite + Unpin,
{
    let a = salin(r1, w1, hitung1);
    let b = salin(r2, w2, hitung2);
    tokio::join!(a, b);
}

async fn salin<R, W>(mut src: R, mut dst: W, hitung: &AtomicU64)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; BUF];
    loop {
        match src.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                hitung.fetch_add(n as u64, Ordering::Relaxed);
                if dst.write_all(&buf[..n]).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = dst.shutdown().await;
}

// ── Diagnostik ────────────────────────────────────────────────────────────────────────

/// Isi `GET /streams` — satu-satunya cara memastikan terowongan benar-benar berdiri, dan
/// (sama pentingnya) melihat entri config yang DITOLAK beserta alasannya.
///
/// Ia mengembalikan JSON telanjang, bukan respons axum: crate ini tak boleh menyeret
/// kerangka HTTP-nya sendiri ke dalam `terowongand`, dan tiap biner memang sudah punya
/// router masing-masing.
pub async fn status<H: Inang>(inang: &H) -> serde_json::Value {
    let st = inang.streams().clone();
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
                "max_koneksi": e.max_koneksi.unwrap_or(DEFAULT_MAX_KONEKSI),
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
        // Pagar mana yang berlaku di BINER INI. Dua build memakai kode terowongan yang
        // sama dengan pagar yang tidak sama; tanpa baris ini keduanya terbaca identik.
        "lapisan": inang.lapisan(),
        "expose": expose,
        "forward": forward,
        "ditolak_saat_muat": st.cacat,
        "tolakan_terakhir": tolakan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kunci SUNGGUHAN, bukan 64 nol berpola: `EndpointId` adalah titik kurva, dan hex
    /// yang panjangnya benar tapi bukan titik yang sah tetap ditolak — persis yang
    /// diinginkan dari salah ketik pubkey di config, tapi ia juga membuat uji yang
    /// memakai konstanta karangan gagal karena alasan yang salah.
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
    fn addr_non_loopback_ditolak() {
        let p = peer();
        assert!(periksa_expose(&expose("panel", "0.0.0.0:3033", &[&p]), &[]).is_err());
        assert!(periksa_expose(&expose("panel", "192.168.1.10:3033", &[&p]), &[]).is_err());
        assert!(periksa_expose(&expose("panel", "127.0.0.1:3033", &[&p]), &[]).is_ok());
    }

    /// Kontrol pembanding yang menentukan: daftar kosong adalah NOL peer. Kalau kelak ada
    /// yang menafsirkannya "semua peer" demi kenyamanan, uji ini yang menghentikannya.
    #[test]
    fn peers_kosong_bukan_berarti_semua() {
        let e = expose("panel", "127.0.0.1:3033", &[]);
        assert!(periksa_expose(&e, &[]).is_err());
    }

    #[test]
    fn peer_bukan_endpoint_id_ditolak() {
        let e = expose("panel", "127.0.0.1:3033", &["bukan-hex"]);
        assert!(periksa_expose(&e, &[]).is_err());
    }

    #[test]
    fn nama_kembar_dan_listen_kembar_ditolak() {
        let p = peer();
        let sudah = vec![expose("panel", "127.0.0.1:3033", &[&p])];
        assert!(periksa_expose(&expose("panel", "127.0.0.1:3034", &[&p]), &sudah).is_err());

        let f1 = Forward { nama: "a".into(), peer: p.clone(), listen: "127.0.0.1:13033".into() };
        let f2 = Forward { nama: "b".into(), peer: p.clone(), listen: "127.0.0.1:13033".into() };
        assert!(periksa_forward(&f1, &[]).is_ok());
        assert!(periksa_forward(&f2, &[f1]).is_err());
    }

    /// Entri cacat tidak boleh menjatuhkan entri sehat di sebelahnya — dan harus
    /// TERCATAT, bukan hilang.
    #[test]
    fn entri_cacat_dilaporkan_dan_yang_sehat_tetap_berdiri() {
        let dir = std::env::temp_dir().join(format!("p2p-stream-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streams.json");
        let p = peer();
        std::fs::write(
            &path,
            format!(
                r#"{{"expose":[
                    {{"nama":"buruk","addr":"0.0.0.0:1","peers":["{p}"]}},
                    {{"nama":"baik","addr":"127.0.0.1:3033","peers":["{p}"]}}
                ]}}"#
            ),
        )
        .unwrap();

        let st = StreamState::load(&path);
        assert_eq!(st.cfg.expose.len(), 1);
        assert_eq!(st.cfg.expose[0].nama, "baik");
        assert_eq!(st.cacat.len(), 1);
        assert_eq!(st.cacat[0].nama, "buruk");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Berkas rusak ≠ berkas kosong. Keduanya menghasilkan nol terowongan, dan hanya satu
    /// yang salah — kalau tak dibedakan, salah ketik satu koma terbaca sebagai "memang
    /// belum dipasang".
    #[test]
    fn berkas_rusak_dilaporkan() {
        let dir = std::env::temp_dir().join(format!("p2p-stream-rusak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("streams.json");
        std::fs::write(&path, "{ ini bukan json").unwrap();

        let st = StreamState::load(&path);
        assert!(st.cfg.expose.is_empty());
        assert_eq!(st.cacat.len(), 1, "berkas rusak wajib tercatat sebagai cacat");
        assert_eq!(st.cacat[0].sisi, "berkas");
        std::fs::remove_dir_all(&dir).ok();
    }
}
