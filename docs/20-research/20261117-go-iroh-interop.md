# Riset: menulis ulang kernel P2P dengan go-iroh

Snapshot 17 Nov 2026. Pertanyaannya: bisakah `daemons/p2p` (p2pd, Rust) dipindah bertahap ke Go **tanpa memutus node yang sudah berjalan**? Motivasinya: build p2pd berat di laptop developer spek rendah.

Kode spike dan bukti mentah ada di `.dlabs/go-iroh-spike/` (lokal mesin, tak berversi): biner `irohspike` (±1 rb baris Go) yang meniru route HTTP dan protokol wire p2pd, skrip skenario per gerbang, dan hasil JSON per percobaan di `results/`.

## Yang diuji

| Komponen | Versi |
|---|---|
| p2pd | iroh 1.0.3, iroh-gossip 0.101.0, automerge 0.5, rustc 1.100.0 |
| Port Go | `github.com/tmc/go-iroh` v0.3.0 (Go murni, tanpa cgo, bukan proyek n0) |
| CRDT Go | `github.com/MichaelMure/gotomerge` v0.1.0 |
| Binding FFI | `git.coopcloud.tech/decentral1se/iroh-go` (dicek, tidak dipakai) |

Topologi: kemenpora-dev (host publik terbuka), dietnyaman (host publik dengan ufw stateful — UDP masuk yang tak diminta dibuang, jadi jalur direct butuh hole punching), homelab (di balik NAT rumah dengan translasi port, node dalam bridge Docker terisolasi supaya mDNS tak menyentuh LAN produksi).

## Hasil per gerbang

| Gerbang | Hasil | Inti bukti |
|---|---|---|
| G0 build | Lulus | Lihat tabel build di bawah |
| G0 identitas | Lulus | File `identity.key` yang sama → EndpointId identik di Go dan Rust |
| G1 handshake ALPN | Lulus | Ping `dlabsos/p2p/0` 8/8 kombinasi Go↔Rust, Rust↔Rust, Go↔Go antar-VPS |
| G2 traversal | **Sebagian** | Antar-VPS setara baseline; dengan NAT rumah, Go yang memanggil Rust di balik NAT tak pernah direct |
| G3 gossip | Lulus | iroh-gossip 0.101 dua arah, payload 3500 B, burst 1000 pesan 1000/1000 tanpa duplikat |
| G4 mailbox | Satu arah | Go→Rust lulus (kecil & 160 KB); Rust→Go terganjal contact-sync (automerge) |
| G5 automerge | **Gagal** | gotomerge bisa membaca snapshot Rust, tapi tulisannya ditolak automerge Rust |
| G6 relay self-host | Lulus | `iroh-relay` versi Go melayani node Rust 1.0.3 dan Go, jalur relay dua arah |
| G7 soak | **Sebagian** | 110 menit stabil secara memori; Go→Rust kehilangan jalur direct sejak menit ke-1; satu putus `authentication failed` di menit ke-22 |

### G0 — biaya build

Diukur di container `--cpus 2 --memory 4g` di VPS yang sama, sebagai pengganti laptop lemah.

| Build | Waktu | RAM puncak | Cache |
|---|---|---|---|
| p2pd `cargo build --release` dingin (LTO penuh, `opt-level=z`) | 5 m 03 d | 1,6 GB | `target/` 725 MB |
| p2pd profil cepat dingin (tanpa LTO, `codegen-units=16`, `opt-level=1`) | 3 m 26 d | 1,1 GB | — |
| p2pd profil cepat, rebuild inkremental | 35 d | 1,1 GB | — |
| `irohspike` Go dingin (termasuk unduh modul) | 58 d | 305 MB | 234 MB |
| `irohspike` Go inkremental | ±1 d | — | — |

`irohspike` baru ±1 rb baris sedangkan p2pd ±15 rb, jadi angka Go belum mewakili port penuh. Selisihnya tetap didominasi dependensi (429 crate di p2pd). Cross-compile `CGO_ENABLED=0` ke darwin/arm64, linux/amd64, linux/arm64, dan windows/amd64 berhasil tanpa toolchain tambahan; biner 10–12 MB.

### G2 — jalur direct

Setiap percobaan me-restart kedua node supaya tak ada jalur tersimpan. "Direct" = `path` `direct` atau `mixed` di respons `/connect`.

| Kategori | Antar-VPS (n=20) | Dengan NAT rumah (n=24) |
|---|---|---|
| Rust→Rust (baseline) | 19 | 18 |
| Rust→Go | 17 | 23 |
| Go→Go | 20 | 17 |
| Go→Rust | 19 | **12** |

Polanya spesifik:
- Go di host publik memanggil **Rust di balik NAT**: 0/12 direct (baseline Rust→Rust di posisi sama 12/12). Koneksi tetap jalan lewat relay.
- Rust di balik firewall stateful memanggil Go di host terbuka: 7/10 direct, median 10,7 dtk sampai direct (baseline 9/10).
- Arah lain setara atau lebih baik dari baseline. Rust di balik NAT memanggil Go justru lebih sering direct dibanding memanggil Rust.

Kesimpulan: koordinasi hole punching (QNT) go-iroh saat menjadi pemanggil belum setara dengan iroh Rust. Matriks interop go-iroh sendiri memang tidak mencakup NAT traversal.

### G3 — gossip

Mesh rust-k ⇄ go-k ⇄ rust-d, dengan kedua node Rust hanya mem-bootstrap ke node Go. Rust-k kemudian mengenal rust-d lewat ForwardJoin yang diteruskan node Go, jadi membership HyParView interop. Penghitung go-k mencatat ±1000 pesan data yang diteruskannya dan diterima Rust. Batas: jalur "hanya lewat Go" murni tidak bisa dipaksa antara dua host publik, karena kedua node Rust akhirnya saling menjadi neighbor langsung.

### G4 — mailbox

Kripto aplikasi p2pd terbukti bisa diport persis:
- X25519 mentah tanpa KDF;
- ChaCha20-Poly1305 dengan nonce 12 byte dan AAD kosong;
- signature ed25519 atas `signing_bytes`;
- bentuk `ciphertext` larik angka dan `c64` base64.

Pesan Go diterima p2pd dengan `sender` terverifikasi. Arah balik gagal karena p2pd hanya mengetahui `enc_pubkey` lawan lewat contact-sync, dan contact-sync memakai sync protocol automerge.

### G5 — automerge

- gotomerge **bisa membaca** snapshot automerge 0.5 dari Rust (nilai `from_rust` terbaca).
- `Merge()` gotomerge **membuang isi dokumen yang dimuat dari snapshot**. Repro ada di `results/gotomerge-repro/`.
- Snapshot yang **ditulis** gotomerge ditolak automerge Rust: `invalid changes: a change referenced an actor index we couldn't find`. Ini terjadi baik lewat gossip maupun merge-sync (`results/g5-rust-reject.log`).
- gotomerge belum punya sync protocol, yang dibutuhkan contact-sync.
- `automerge-go` resmi memakai cgo ke pustaka Rust, jadi tidak menghapus kebutuhan toolchain Rust.

Akibatnya pipa `doc`, `contacts`, dan merge-sync belum punya jalur Go yang interop dengan node Rust.

### G6 — relay self-host

`cmd/iroh-relay` dari go-iroh (HTTP, port 47340) dipakai sebagai satu-satunya relay oleh p2pd (`relay_url` di `config.json`) dan oleh node Go relay-only. Ping dua arah lewat relay itu berhasil.

### G7 — soak

Go di kemenpora ⇄ Rust di dietnyaman selama 110 menit, 135 sampel. Tiap sampel berisi ping dua arah; setiap sampel kedua juga menyiarkan satu pesan gossip ke masing-masing arah.

- Ping: Go→Rust 134/135, Rust→Go 135/135.
- Memori datar: Go 8,2 → ±10 MB, Rust 5,4 → 9,5 MB. Tidak ada tanda kebocoran.
- **Jalur direct tidak bertahan dari sisi Go.** Rust→Go direct 135/135, tapi Go→Rust di pasangan yang sama turun ke relay sejak menit ke-1 dan tak pernah kembali (131 relay, 3 direct). Ini konsisten dengan G2: kelemahan ada di go-iroh sebagai pemanggil.
- **Satu putus koneksi di menit ke-22.** p2pd mencatat `accepting failed: ... authentication failed` untuk koneksi masuk. Pada detik yang sama ping Go→Rust gagal dan neighbor gossip putus. Penyebab pastinya belum dibedah; kandidatnya adalah resumption sesi/0-RTT atau key update QUIC antara fork quic-go dan noq.
- Gossip hanya 13/67 per arah, semuanya sebelum putus itu. Setelah putus, tidak ada yang bergabung ulang:
  - `irohspike` tidak punya loop rejoin, padahal p2pd punya;
  - loop rejoin p2pd hanya memanggil kontaknya, sedangkan node Go di uji ini bukan kontak.
  
  Hilangnya pesan karena itu adalah artefak uji. Putusnya koneksi sendiri bukan.

## Jebakan yang ditemukan

- **go-iroh tidak mempublikasikan alamat endpoint sendiri.** Endpoint Rust melakukannya otomatis. Di Go, aplikasi harus memantau `Endpoint.WatchAddr()` dan memanggil `AddressLookupServices.Publish`; tanpa itu node Go tak bisa ditemukan lewat id.
- **Relay bawaan go-iroh adalah canary n0** (`*.relay.n0.iroh-canary.iroh.link`), berbeda dari relay produksi yang dipakai iroh 1.0.3 (`*.relay.n0.iroh.link`). Interop tetap jalan, tapi produksi sebaiknya memakai `relay_url` eksplisit.
- **Resolver DNS menyimpan NXDOMAIN record pkarr hingga ±14 hari.** TTL SOA `dns.iroh.link` 1.209.600 detik, dan resolver Vultr (108.61.10.10) memakainya. Id yang di-lookup sebelum sempat dipublikasikan "hilang" selama itu di resolver tersebut, sedangkan 1.1.1.1 tetap mengembalikan record-nya. Ini berlaku untuk node Rust maupun Go. Di Go, menambahkan `N0PkarrResolver` (HTTP) sebagai resolver kedua mengatasinya.
- **Uji jarak jauh lewat SSH perlu multiplexing.** Satu koneksi SSH per `curl`/`docker` menabrak `MaxStartups` sshd di host tujuan.

## Keputusan

Kernel P2P **layak dipindah ke Go, tapi ditunda**. Tujuannya: seluruh daemon DLabsOS satu bahasa, dan developer tak perlu toolchain Rust. Pekerjaannya tercatat di `.dlabs/handovers/pending-work.yml` (klaster `p2pd_ke_go`). Saat dimulai, keputusannya dicatat sebagai ADR P2P baru.

## Rekomendasi

**Belum: jangan pindahkan p2pd ke Go sekarang.** Transport (handshake, gossip, mailbox satu arah, relay) terbukti interop dengan node 1.0.3 yang berjalan. Tapi dua hal memblokir migrasi bertahap tanpa memutus mesh:

1. **Automerge** (G5). Pipa `doc`, `contacts`, dan merge-sync tidak bisa diport tanpa salah satu dari:
   - implementasi automerge Go yang interop, yang belum ada;
   - format wire baru untuk pipa-pipa itu, yang berarti putus dengan node lama di pipa tersebut;
   - tetap memakai Rust untuk bagian ini.
2. **Jalur direct dari sisi Go** (G2, G7). Go sebagai pemanggil ke Rust di balik NAT tak pernah mencapai direct, dan pada koneksi berumur panjang jalur direct Go→Rust hilang dalam satu menit. Lalu lintas jatuh ke relay, yang menurunkan kualitas panggilan dan transfer besar. Putus `authentication failed` di G7 juga belum terjelaskan.

Untuk masalah aslinya (build berat di laptop), jalur yang tidak berisiko adalah **mendistribusikan biner `p2pd` prebuilt dari CI** dan memakai profil build cepat bagi yang memang mengubah p2pd.

## Jalur migrasi tanpa memutus mesh

Isi pipa `doc` dan `contacts` di p2pd hanyalah map datar key→string dengan last-write-wins. Itu tidak butuh automerge penuh, jadi pemblokir automerge bisa dihapus dari sisi Rust lebih dulu:

1. **Di p2pd Rust**, tambahkan format LWW map sederhana untuk `doc`, `contacts`, dan merge-sync di ALPN baru. Format automerge tetap dilayani. Rilis dan tunggu sampai semua node naik.
2. **Bedah dua masalah go-iroh**: Go sebagai pemanggil ke Rust di balik NAT tak pernah direct, dan putus `authentication failed` di soak. Perbaiki, atau laporkan ke proyek go-iroh.
3. **Port ke Go** (±15 rb baris; bagian terbesar `custody`, `mailbox`, `tasks`). Port hanya bicara format LWW dan transport yang sudah terbukti interop. Node Rust dan Go hidup berdampingan selama masa transisi. Uji ulang dengan `.dlabs/go-iroh-spike/scenarios/` di harness tiga host.
4. **Cabut format automerge** setelah tak ada node yang memakainya.

Langkah 1 dan 2 berguna apa pun hasil akhirnya, jadi keduanya titik mulai yang aman.

Layak ditinjau ulang bila:
- gotomerge (atau implementasi lain) lolos uji tulis/merge terhadap automerge Rust dan punya sync protocol;
- go-iroh memperbaiki hole punching sisi pemanggil (laporkan temuan G2 ke proyeknya);
- atau ada keputusan sadar untuk mengganti format pipa `doc`/`contacts`.

Ulang uji dengan skrip `.dlabs/go-iroh-spike/scenarios/` saat salah satu syarat itu terpenuhi.
