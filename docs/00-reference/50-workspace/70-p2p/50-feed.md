# `feed()` Pipe — Append-Only, Fork-Aware

Kernel primitive for audit trails: append-only, content-addressed, fork-aware, no auto-merge; domain validation and conflict resolution stay in the application above. DMarket and DWallet are built on it. Routes: [`10-transport-api.md`](10-transport-api.md).

`FeedEvent { app, feed_id, event_id, refs[], seq, payload:bytes-opaque, sender, signature }`.

## Contract

- `event_id = hex(sha256(canonical_bytes))` (content address, structural integrity). Signed (ed25519) but **not** encrypted; plugins encrypt payloads themselves if needed.
- **Ingest:** verify hash+sig → trust gate (sender must be a known contact) → dedupe by hash → refs incomplete? **quarantine** (no emit) → store (NO-DELETE of valid events) → fork detection (`same seq, different event_id` → emit `feed_fork`, store BOTH branches) → emit `feed` → reprocess quarantine.
- The kernel never picks a canonical fork or validates the domain; the **plugin** computes the canonical view from the DAG (PHP/JS, on demand, cached in plugin SQLite). Kernel = blind storage + audit trail + equivocation evidence.
- Catch-up `FEED_SYNC` = inventory exchange (`have` → `{push,want}` → `push`). Only quarantine is evicted (TTL); valid events never; over-cap disk → backpressure `feed_full`.
- **`seq` = DAG depth of the whole feed, not per-writer order:** `max(parent.seq)+1` from `refs`; empty `refs` are filled with heads of the **whole** feed incl. other writers (`daemons/p2p/src/feed.rs:532-546`). A fork is "same `seq`, different `event_id`" regardless of `sender` (`feed.rs:365-374`), so two writers appending concurrently trigger `feed_fork` with nobody lying. Ingest/catch-up run only for subscribed feeds (`feed.rs:288,444`).
- **Consumer pattern: one `feed_id` per writer**, explicit `refs` to own events, domain order in the payload (avoids false fork detection from concurrent writes on a multi-writer feed).
- **DWallet:** the kernel gives NO finality/consensus; plugins design the domain (single-writer-per-account, seq=total-order, fork=equivocation evidence, by-hash referential validation, no finality before completeness).

## SDK

- JS `ctx.p2p.feed(app)` (payload base64 on the wire).
- PHP `P2pService::{feedAppend,feedInventory,feedGet,feedHeads}`; events arrive via `php artisan p2p:listen` → job → plugin SQLite; on-demand catch-up via inventory/get.

## Why one generic primitive

Rust stays 100% kernel-owned with zero Rust work for DMarket/DWallet; only validation/canonicality is domain and lives in the plugin. See `plugins/DMarket/docs/60-operational-gates.md`.

## Rejected alternatives

- Multi-writer feed consumers — concurrent writes cause false fork detection (use one feed per writer).
