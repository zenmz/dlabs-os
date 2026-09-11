# Core Communication P2P — Index

Layer komunikasi P2P **bawaan kernel** — selalu hidup, tak bisa di-uninstall. Kapabilitas
transport & sinkronisasi dipakai ulang fitur apa pun (chat, transfer, meeting, streaming,
**kolaborasi dokumen** task/handover, marketplace/wallet lewat pipa `feed`) lewat `ctx.p2p`.
Peer P2P-nya adalah **daemon** tiap mesin, bukan browser → masalah NAT browser hilang;
browser cukup bicara ke daemon lokal (pola sama metricsd).

Topik ini berbentuk folder ber-README karena sudah jadi klaster ≥ 7 sub-dokumen mandiri
(konsep, API/modul, directory/discovery, tiap pipa generik, trust model), masing-masing enak
dibaca lepas. Lihat aturan skala dokumen di
[`00-naming-convention.md`](../../../00-naming-convention.md).

> **Perilaku plugin DChat** (reply/edit/reaksi/receipt/mention/voice-note/call/PiP/grup)
> **TIDAK** ada di dokumen manapun di folder ini — itu murni konsumsi plugin di atas pipa
> generik, dokumentasinya di
> [`plugins/DChat/README.md`](../../../../plugins/DChat/README.md). Dokumen di
> folder ini hanya boleh berisi hal yang **kernel/daemon tahu**, bukan arti/perilaku
> domain di atasnya (lihat "Batas kernel vs plugin" di bawah).

## Batas kernel vs plugin

Kernel hanya tahu **bentuk pipa transport**, bukan **arti payload**. Tak ada satu pun
semantik domain (chat/marketplace/wallet) di Rust — semua jadi profil plugin di atas lima
pipa generik. Aturan batas: kode `daemons/p2p/src/` tak boleh menafsir isi payload — plugin
yang memberi arti.

```mermaid
flowchart TB
    subgraph Plugin["Plugin/Widget (domain, TIDAK di Rust)"]
        DChat["DChat — doc()"]
        DAgent["Agent AI↔AI — mailbox(app: dagent)"]
        DMarket["DMarket — feed(app: dmarket)"]
        DWallet["DWallet — feed(app: dwallet)"]
    end

    subgraph SDK["SDK tipis (nol logic domain)"]
        JS["client.js — ctx.p2p.*"]
        PHP["P2pService.php"]
    end

    subgraph Kernel["daemons/p2p (Rust, buta-domain)"]
        Mailbox["mailbox.rs — 1:1, dedupe(app,id)"]
        Fabric["fabric.rs — topic pubsub + TopicMode"]
        Doc["doc.rs — CRDT-LWW opaque"]
        Feed["feed.rs — append-only fork-aware opaque"]
        Stream["stream.rs — terowongan byte berpagar"]
        Substrat["crypto / contacts / ca / blob / signal / diagnostics"]
    end

    DChat --> JS --> Doc
    DChat -. "signal (WebRTC), contacts, config, ICE" .-> PHP
    DAgent --> PHP --> Mailbox
    DMarket --> PHP --> Feed
    DWallet --> PHP --> Feed
    PHP -. via Workspace\P2pController /api/p2p/* .- Substrat
    Mailbox --- Substrat
    Doc --- Substrat
    Feed --- Substrat
    Fabric --- Substrat
```

DChat bukan konsumen JS murni: jalur utama pesan chat lewat `client.js` (`ctx.p2p.doc`), tapi
panggilan suara/video (`p2p.signal(...)` di `CallPanel.svelte`) serta kontak/config/ICE tetap
lewat `P2pService.php` via route `/api/p2p/*` (`Workspace\P2pController`) — sama seperti
DAgent/DMarket/DWallet, cuma bukan untuk mailbox/feed. Kedua SDK (JS & PHP) ujung-ujungnya
memanggil daemon Rust yang **sama** lewat HTTP; PHP tidak menyimpan state P2P sendiri, cuma
proxy tipis.

## Peta dokumen

| Dokumen | Isi |
|---|---|
| [`00-konsep-topologi.md`](00-konsep-topologi.md) | Model desentralisasi, peer=daemon, dial-by-key, CRDT konvergen, catch-up sync |
| [`10-transport-api.md`](10-transport-api.md) | Kontrak stabilitas, tabel route HTTP + SSE, ALPN, **pipa `stream`** (terowongan byte berpagar), peta modul Rust |
| [`20-contacts-directory.md`](20-contacts-directory.md) | `ContactStore`, LAN mDNS, presence cache (Cloudflare Workers KV), sync kontak swarm transitif, **liveness & ghost pruning** (`liveness.json`) |
| [`30-doc-fabric.md`](30-doc-fabric.md) | Pipa `doc()` — shared state CRDT-LWW generik (`ctx.p2p.doc`) |
| [`40-mailbox.md`](40-mailbox.md) | Pipa `mailbox()` — kirim 1:1 terenkripsi point-to-point (`ctx.p2p.mailbox`) |
| [`50-feed.md`](50-feed.md) | Pipa `feed()` — append-only content-addressed fork-aware, **paling penting untuk DMarket/DWallet** |
| [`60-trust-resilience.md`](60-trust-resilience.md) | Jaminan ketahanan kernel (atomic write, resync, gating), NAT/relay/signaling media |
| [`80-sentinel.md`](80-sentinel.md) | Colekan sentinel — perambatan muatan yang tak muat di frame gossip (colek kecil, tarik penuh lewat ALPN), termasuk rantai percobaan saat tarikannya gagal |

## Komponen

- **Daemon `p2pd`** (`daemons/p2p/`, Rust + [iroh](https://www.iroh.computer) 1.0) — dimiliki
  **core** (bukan widget/plugin). `DaemonManager::discover()` men-scan `daemons/*/manifest.json`
  sebagai sumber daemon core → tak pernah ke-sweep orphan (non-uninstall). Build `cargo`
  (`buildPath()` +`~/.cargo/bin`), dibangun `daemon:sync` dan dijalankan `drunnerd` seperti daemon lain.
- **SDK `ctx.p2p`** (`resources/js/kernel/p2p/client.js`) — singleton, satu koneksi SSE dibagi
  semua konsumen; degrade halus bila daemon mati. Di-wire ke ctx widget (`widgetContext.js`)
  & plugin (`Window.svelte`). Daftar metode lengkap + event:
  [`10-transport-api.md`](10-transport-api.md).
- **Backend core** — `App\Services\P2pService` (base daemon, relay/ICE swappable, tulis
  `config.json`, **proxy kontak** ke store CRDT daemon), `Workspace\P2pController`
  (`/api/p2p/*`: info, kontak, config). Kontak tinggal di dokumen CRDT daemon
  (`contacts.automerge`), bukan tabel SQLite — proxy via `P2pService::{listContacts,
  addContact,removeContact}`, identifier = `endpoint_id`. CSRF-except `api/p2p/*`.

## Konsumen

Plugin/widget apa pun memakai `ctx.p2p`. Katalog konsumen = filesystem (tak dienumerasi di
sini, lihat [`00-naming-convention.md`](../../../00-naming-convention.md) soal aturan ini).
Detail perilaku tiap konsumen ada di README paketnya sendiri, mis.
[`plugins/DChat/README.md`](../../../../plugins/DChat/README.md) (chat 1:1, reaksi,
balas/edit, receipt, mention, transfer file, call/PiP).
