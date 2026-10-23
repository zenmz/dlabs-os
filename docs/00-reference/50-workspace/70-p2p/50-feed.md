# Pipa `feed()` — Append-Only Fork-Aware

> Index folder: [`README.md`](README.md). Untuk kontrak route persis, lihat
> [`10-transport-api.md`](10-transport-api.md) §Empat pipa. **Dokumen paling penting untuk
> DMarket/DWallet** — keduanya dibangun di atas pipa ini.

`FeedEvent { app, feed_id, event_id, refs[], seq, payload:bytes-opaque, sender, signature }`.

## Kontrak

- `event_id = hex(sha256(canonical_bytes))` — content-address & integritas STRUKTURAL.
- Signed wajib (ed25519 identitas), **tak** dienkripsi (shared state multi-reader; plugin
  enkripsi payload sendiri kalau butuh rahasia).
- Ingest: verifikasi hash+sig → gerbang trust (sender wajib kontak dikenal) → dedupe
  by-hash → refs belum lengkap? **quarantine** (jangan emit) → simpan (NO-DELETE event
  valid) → deteksi fork (`same seq beda event_id` → emit `feed_fork`, simpan KEDUA
  cabang) → emit `feed` → reprocess quarantine.
- Kernel **tak pernah** memilih fork canonical / memvalidasi domain. **Plugin** menghitung
  canonical view dari DAG (fungsi fork-choice miliknya) — di PHP/JS, on-demand, cache di
  SQLite plugin. Kernel = storage buta + audit trail + bukti equivocation.
- Catch-up `FEED_SYNC` = inventory-exchange (`have` → `{push,want}` → `push`), bukan merge
  snapshot. Eviction: hanya quarantine yang di-evict (TTL); event valid tak pernah di-LRU;
  over-cap disk → backpressure `feed_full` (bukan silent drop).
- **`seq` = kedalaman DAG seluruh feed, bukan urutan per penulis**: `max(parent.seq)+1`
  dari `refs`; `refs` kosong saat append diisi heads **seluruh** feed, termasuk event
  penulis lain (`daemons/p2p/src/feed.rs:532-546`). Fork = "`seq` sama, `event_id` beda"
  tanpa melihat `sender` (`feed.rs:365-374`), jadi dua penulis yang append bersamaan ke
  satu feed memicu `feed_fork` walau tak ada yang berbohong. Kernel tak mengikat penulis ke
  feed; ingest dan catch-up hanya berjalan untuk feed yang di-subscribe
  (`feed.rs:288,444`). Pola konsumen yang aman: satu `feed_id` per penulis, `refs`
  eksplisit ke event milik sendiri, urutan domain di payload (ADR-215).
- **DWallet conservation-of-value**: kernel TIDAK memberi finalitas/konsensus. Plugin wajib
  desain domain (single-writer-per-account, seq=total-order, fork=bukti equivocation,
  validasi referensial by-hash, "jangan final sebelum yakin lengkap"). Kernel = fondasi.

```mermaid
sequenceDiagram
    participant P as Plugin (append)
    participant K as Kernel feed.rs
    participant S as Store (content-addressed)
    participant Q as _quarantine/

    P->>K: FeedEvent {app,feed_id,refs[],payload,sig}
    K->>K: verify hash + sig (verify_structural)
    K->>S: sudah ada event_id ini? (dedupe by-hash)
    alt refs belum lengkap
        K->>Q: quarantine (jangan emit)
    else refs lengkap
        K->>S: simpan (NO-DELETE, event valid tak pernah di-evict)
        K->>K: detect_and_emit_fork (same seq, beda event_id?)
        alt fork terdeteksi
            K-->>P: SSE feed_fork {seq,a,b} — simpan KEDUA cabang
        end
        K-->>P: SSE feed {event}
        K->>Q: reprocess_quarantine (anak yang menunggu refs ini)
    end
```

## SDK

- JS `ctx.p2p.feed(app)` — payload base64 di wire, lihat
  [`10-transport-api.md`](10-transport-api.md) §SDK.
- PHP `App\Services\P2pService::{feedAppend,feedInventory,feedGet,feedHeads}` — pengirim
  tipis; event feed diterima via jembatan SSE `php artisan p2p:listen` → job → SQLite
  plugin; catch-up on-demand via inventory/get.

## Rasionale — kenapa satu primitif generik, bukan store-per-produk

Keputusan (2026-07-26, lihat
`60-decision-register.md` (`plugins/DMarket/docs/60-decision-register.md`)):
Rust 100% kernel-owned + **nol pekerjaan Rust saat DMarket/DWallet coding**. Sebelumnya
sempat dipertimbangkan `ValidatedAppendChain` per-produk di Rust — dibatalkan karena
melanggar batas kernel-buta-domain. Dekomposisi: lapisan transport/struktur (append-only +
fork-detection + inventory catch-up) generik & dibagi; hanya validasi/canonicality yang
domain, dan itu pindah 100% ke plugin (PHP/JS, on-demand, cache SQLite plugin).
