# Konsep & Topologi

> Index folder: [`README.md`](README.md). Dokumen ini murni **konsep/rasionale** — kontrak
> route persis ada di [`10-transport-api.md`](10-transport-api.md).

DLabsOS membalik model client-server: **tak ada server pusat** yang memegang pesan/state.
Tiap mesin adalah **peer setara** yang menyimpan datanya sendiri lalu menyinkronkannya
langsung ke peer lain.

## Peer = daemon, bukan browser

Browser hanya bicara ke daemon lokal (`127.0.0.1:3040`, SSE + HTTP) — daemon `p2pd`-lah yang
jadi warga jaringan [iroh](https://www.iroh.computer). Sengaja: browser tak bisa menerima
koneksi masuk (NAT/firewall), daemon bisa (hole-punch/relay).

```mermaid
flowchart LR
    subgraph MA [Mesin A - Budi]
        BA[Browser<br/>workspace Svelte] -->|SSE + HTTP<br/>127.0.0.1:3040| DA[p2pd<br/>peer iroh]
        DA --> STA[(CRDT store<br/>Automerge/disk)]
    end
    subgraph MB [Mesin B - Rani]
        DB2[p2pd<br/>peer iroh] -->|SSE + HTTP| BB[Browser<br/>workspace Svelte]
        DB2 --> STB[(CRDT store<br/>Automerge/disk)]
    end
    DA <==>|"dial-by-key EndpointId<br/>gossip / sync / blob"| DB2
    DA -. "NAT ketat" .-> RELAY[iroh-relay<br/>+ coturn]
    DB2 -. relay .-> RELAY
```

## Dial-by-key, bukan by-IP

Peer dialamati **public key** (`EndpointId`, ed25519), bukan IP:port. iroh menemukan alamat
nyata via discovery (pkarr/DNS) lalu hole-punch NAT; kalau gagal (symmetric NAT) jatuh ke
relay. Alamat boleh berubah (pindah WiFi) — identitas key tetap.

## Decentralized DB — konvergen tanpa server pusat

State (dokumen, shared state plugin) bukan di satu DB pusat; tiap peer punya salinan **CRDT**
([Automerge](https://automerge.org)) sendiri. Perubahan lokal langsung dipakai (offline-first),
lalu di-*merge* ke peer. CRDT menjamin: tak peduli urutan/keterlambatan merge, **semua peer
konvergen ke state yang sama** tanpa koordinator.

```mermaid
flowchart TB
    subgraph PA [Peer A]
        A1["tulis lokal<br/>key:1 = value"] --> A2[(doc Automerge A)]
    end
    subgraph PB [Peer B]
        B1["tulis lokal<br/>key:2 = value"] --> B2[(doc Automerge B)]
    end
    A2 -->|snapshot| M{"merge<br/>commutative + idempoten"}
    B2 -->|snapshot| M
    M --> C["state konvergen<br/>identik di kedua peer"]
```

Dua desain membuat ini bekerja untuk peer **independen** (identity beda, tak berbagi genesis):

- **Flat-scalar.** Tiap datum = satu scalar di `ROOT` (key opaque bagi kernel). TANPA nested
  object — dua dokumen peer independen yang `put_object` nested di key sama akan konflik
  (satu kalah, isinya hilang).
- **Catch-up sync saat peer kembali online.** Perubahan yang dibuat saat lawan offline TIDAK
  hilang: begitu `NeighborUp`, kedua sisi tukar snapshot penuh & saling melengkapi.

```mermaid
sequenceDiagram
    participant A as Peer A
    participant B as Peer B
    A->>A: put key:2 (B offline → gossip tak sampai)
    Note over A,B: B mati / jaringan putus
    B-->>A: NeighborUp (B online lagi)
    A->>B: snapshot dok A
    B->>B: merge → key:2 muncul
    B->>A: snapshot dok B (sesudah merge)
    A->>A: merge → konvergen dua arah
```

### Langganan topic hidup di MEMORI — dan itu ada konsekuensinya

`node.topics` (registry subscribe gossip) tidak dipersist. Daemon restart = semua langganan
lupa. Yang menyelamatkannya adalah **rehidrasi dari disk**: `docs/*.automerge` dipindai untuk
topic doc, direktori `feed/{feed_id}/` untuk feed (`tasks.rs` `resubscribe_missing_topics`).
Karena itu setiap subscribe **wajib meninggalkan jejak di disk walau belum ada satu event
pun** — `doc.rs` menulis `.automerge` kosong, `feed.rs` memanggil `ensure_feed()`.

Pemindai itu jalan saat boot **dan** tiap tick `spawn_gossip_health`, bukan sekali saja.
Alasannya: reader yang mati mencabut entri langganannya sendiri (lihat di bawah), jadi tanpa
penyembuh berkala satu error transien dari stream gossip akan menghapus langganan itu untuk
sisa umur proses.

Kalau rehidrasi itu tidak ada, kegagalannya **senyap total dan menyesatkan**: node yang restart
berhenti mem-broadcast append-nya sendiri, menolak gossip masuk, dan menjawab kosong saat peer
lain minta catch-up — sementara **mailbox tetap lancar** karena mailbox dial langsung per pesan
dan tak butuh keanggotaan swarm sama sekali. Gejalanya jadi "P2P baik-baik saja, cuma katalog
tak update". Ini betul-betul terjadi di uji lintas-host, bukan skenario hipotetis.

Alat & aturan yang lahir dari kejadian itu:

- `GET /topics` — satu-satunya jendela ke registry langganan. `/presence/online` hanya bilang
  "kosong", tak bilang topic mana yang hilang.
- `spawn_gossip_health` (tiap 5 menit) melakukan dua hal: memasang kembali langganan yang
  **hilang** dari registry, lalu me-`join_peers` topic yang ada tapi **nol tetangga**. Yang kedua
  menutup kasus di luar jangkauan rehidrasi: kedua peer hidup terus tapi keanggotaan swarm mati
  diam-diam (partisi, relay putus, `Lagged`) — `NeighborDown` sendiri tak memicu apa pun.
- **Subscribe yang membawa bootstrap tak pernah jadi no-op.** Kalau topic sudah ter-subscribe,
  `ensure_subscribed` tetap men-dial ulang bootstrap **dan** menarik catch-up lewat ALPN. Tanpa
  ini, perintah catch-up jadi no-op sempurna saat tak ada `NeighborUp` baru: subscribe, baca
  inventory lokal sendiri, lapor "semua duplicate".
- **Catch-up tak lagi bergantung pada gossip.** `catch_up_with` menarik langsung lewat
  `FEED_SYNC`/`MERGE_SYNC` tanpa menunggu tetangga baru — berbatas 15 detik per dial, 8 jatah
  konkurensi se-proses, peer online didahulukan lalu sisanya diacak (memotong N pertama dari
  daftar deterministik membuat kontak yang sama terus dicoba).
- **Reader yang mati mencabut entrinya sendiri**, dijaga penanda generasi supaya reader sekarat
  tak mencabut langganan penggantinya. Tanpa penanda itu, entri yatim membuat setiap
  resubscribe berikutnya jadi no-op permanen.
- `feed_append` mengembalikan `broadcast: false` kalau topic-nya tak ter-subscribe. Tanpa
  bendera itu pemanggil membaca sukses polos padahal tak ada yang mendengar.

## Transport iroh — ringkas

Dial **by public key** (`EndpointId`), bukan IP. Preset N0 = discovery pkarr/DNS + relay n0
default. Beberapa protokol di atas satu `Router` (per-ALPN) — daftar lengkap + kategori
kernel-generic vs domain-built-in ada di [`10-transport-api.md`](10-transport-api.md). Semua
event masuk lewat **satu SSE** `GET /events`. Topic = 32-byte hex — daemon topic-agnostic,
tak pernah menafsir isi topic (chat/doc/dst = urusan pemanggil).
