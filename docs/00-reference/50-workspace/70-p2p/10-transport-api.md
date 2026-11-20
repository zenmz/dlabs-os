# Transport & API Reference

`p2pd` (`daemons/p2p/`) routes, SSE, ALPN, gossip frame limit, presence evidence, module map, SDK. Concepts: [`00-concepts-topology.md`](00-concepts-topology.md). Blob/custody: [`11-blob-custody.md`](11-blob-custody.md); tunnels: [`12-stream-tunnel.md`](12-stream-tunnel.md).

**Stability contract:** routes are called **only** via `ctx.p2p` (`resources/js/kernel/p2p/client.js`) or `App\Services\P2pService`; a route/field change updates both in the same commit.

## Five pipes (payloads opaque)

`TopicMode {Ephemeral, MergeDoc, AppendFeed}` is chosen by the caller at subscribe ([boundary](README.md#kernel-vs-plugin-boundary)).

| Pipe | Semantics | Module | Main routes | SSE | Detail |
|---|---|---|---|---|---|
| **mailbox** | 1:1 encrypted, at-least-once, dedupe `(app,id)`, store-and-forward, durable landing, verified `sender` | `mailbox.rs` | `POST /mailbox/send`, `GET /mailbox/status`, `GET /mailbox/inbox`, `POST /mailbox/ack` | `mailbox`, `delivered` | [`40-mailbox.md`](40-mailbox.md) |
| **topic** | ephemeral broadcast | `fabric.rs` | `POST /topics/subscribe`, `/topics/publish` | `topic` | — |
| **doc** | CRDT-LWW shared state, optional per-topic encryption | `doc.rs`, `merge_sync.rs` | `POST /docs`, `/docs/put`, `/docs/put_many`, `/docs/delete`, `/docs/forget`, `/docs/key`, `GET /docs/entries` | `change` | [`30-doc-fabric.md`](30-doc-fabric.md) |
| **feed** | append-only, content-addressed, fork-aware | `feed.rs` | `POST /feed/subscribe`, `/feed/append`, `GET /feed/inventory`, `/feed/get`, `/feed/heads`, `/feed/status` | `feed`, `feed_fork`, `feed_full` | [`50-feed.md`](50-feed.md) |
| **stream** | guarded byte tunnel | `stream.rs` | `GET /streams` | — | [`12-stream-tunnel.md`](12-stream-tunnel.md) |

## Substrate routes

| Route | Method | Module | `ctx.p2p` | Notes |
|---|---|---|---|---|
| `/healthz` | GET | `boot.rs` | – | |
| `/identity` | GET | `diagnostics.rs` | `identity()` | |
| `/config` | GET/POST | `diagnostics.rs` | `config.get/set` | `restart_required` in POST response |
| `/config/nickname/refresh` | POST | `diagnostics.rs` | – | re-read nickname + push to connected peers ([`20-contacts-directory.md`](20-contacts-directory.md)) |
| `/connect` | POST | `diagnostics.rs` | – | direct/relay diagnostics |
| `/crdt/contacts`, `/{id}`, `/{id}/local-name` | GET/POST/DELETE/PUT | `contacts.rs` | `contacts.*` | via `P2pService` |
| `/crdt/contacts/search` | GET | `contacts.rs` | `contacts.search()` | same visibility predicate as `/crdt/contacts` (`?include_stale=1`) |
| `/trust/qr/issue` | POST | `trust.rs` | – | QR nonce; used by `POST /api/p2p/trust/qr-nonce` |
| `/pins`, `/pins/status`, `/pins/{id}` | GET/PUT | `pins.rs` | – | [`60-trust-resilience.md`](60-trust-resilience.md) |
| `/ca/status`, `/ca/issue`, `/ca/import-cert`, `/ca/trust`, `/ca/trust/{pubkey}` | GET/POST/DELETE | `ca.rs` | – | |
| `/blobs*`, `/custody/status` | various | `blob.rs`, `custody.rs`, `blob_store.rs` | `sendFile/fileUrl/pullFile/blobPins/blobPin` | [`11-blob-custody.md`](11-blob-custody.md) |
| `/streams` | GET | `stream.rs` | – | |
| `/signal` | POST | `signal.rs` | `signal()` | opaque WebRTC SDP/ICE relay |
| `/lan/neighbors`, `/presence/search`, `/presence/online` | GET | `diagnostics.rs` | `lan.neighbors/presence.search` | `/presence/online` = **gossip swarm** membership (see Presence), **not** iroh connectivity: mailbox can flow while it is empty |
| `/topics` | GET | `fabric.rs` | – | live gossip subscriptions + neighbors; counts are OUR BOOKKEEPING (`source: presence-bookkeeping`) |
| `/gossip/stats` | GET | `diagnostics.rs` | – | iroh-gossip actor metrics (`neighbor_up/down`, `msgs_data_sent/recv`, `actor_tick_dialer_*`, plus `events_dropped`); process-global, read as a **delta** |
| `/events` (SSE) | GET | `boot.rs`, `fabric.rs` | `on()` | one stream; substrate events: `signal`, `presence`, `identity` (snapshot-on-connect), `contacts`, `pin_status`, `file`/`file-progress`. `presence_snapshot` is **never emitted** (dead listener in `client.js`; pull `GET /presence/online`). `delivered` fires on direct AND retry/proxy success. **`lagged`** = this subscriber dropped events; consumers recover (`p2p:listen` drains the inbox, `client.js` re-pulls presence+pin snapshots) |

ALPN: `GOSSIP`, `PING`, `BLOB`, `BLOB_PULL`, `CUSTODY_STORE`, `CUSTODY_DELIVER`, `SIGNAL`, `CONTACT_SYNC`, `MAILBOX` (+relay), `MERGE_SYNC`, `FEED_SYNC`, `STREAM`.

## Gossip frame limit 4096: violating it drops the connection

`Gossip::builder()` (`boot.rs`) does not call `max_message_size`, so iroh-gossip's default applies; raising it breaks old peers (`read_lp` uses the receiver's limit). Doc wire = full snapshot and `MAX_FEED_PAYLOAD` = 400 KB, so oversize is normal (DMarket catalog events ~5550 bytes). `doc.rs`/`feed.rs` **skip broadcast** for payloads ≥ `GOSSIP_PAYLOAD_LIMIT` (`fabric.rs`) and use both:

1. **Sentinel poke** (~190 bytes): receivers pull via merge-sync/feed-sync ([`80-sentinel.md`](80-sentinel.md)).
2. **Targeted push** over ALPN to `online_peers ∪ topic_members` (cap 8).

`/topics/publish` (no fallback) **rejects** oversize. Traps: `GossipSender::broadcast()` always returns `Ok` (queues only); `send.finish()` on push paths does not mean "accepted" (wait for ack before dropping the `Connection`).

## Presence evidence

- A restarted node can RECEIVE gossip without `NeighborUp`; each `Received` also marks `delivered_from` alive.
- `NeighborDown` is **not guaranteed**; the `spawn_gossip_health` tick (5 min) runs `reap_ghost_presence()`: one `PING_ALPN` probe per peer, mute ones removed via `presence_down` (SSE `offline`).
- `/presence/online` and `/topics` are derived; to prove a gossip defect start from `/gossip/stats`.

## Rust module map (`daemons/p2p/src/`)

| File | Responsibility |
|---|---|
| `main.rs`, `cli.rs`, `settings.rs`, `util.rs` | entrypoint, CLI, config, helpers |
| `boot.rs` | two-phase bootstrap `prepare_local()`/`join_network()` (local readiness is a structural, typed guarantee before the daemon is reachable), HTTP router, ALPN |
| `state.rs` | `Node`, `TopicMode`, shared state |
| `crypto.rs` | ECDH X25519, ChaCha20-Poly1305 |
| `fabric.rs` | `ensure_subscribed`, by-mode `topic_reader`, SSE fan-in |
| `merge_sync.rs`, `doc.rs` | CRDT catch-up, `DocStore` |
| `contacts.rs` | `ContactStore`, contact-sync |
| `local_names.rs`, `pins.rs`, `trust.rs`, `liveness.rs` | per-node LOCAL JSON stores (NOT CRDT); `trust.rs` also owns `TRUST_QR_ALPN` + nonce flow |
| `feed.rs`, `mailbox.rs`, `sentinel.rs` | pipes ([`50-feed.md`](50-feed.md), [`40-mailbox.md`](40-mailbox.md), [`80-sentinel.md`](80-sentinel.md)) |
| `ca.rs`, `blob.rs`, `signal.rs` | CA, file transfer, signaling |
| `custody.rs`, `blob_store.rs` | custody; `incoming/` housekeeping (**only owner of deletion** there) |
| `stream.rs` | adapter: `impl Inang for Node` + `GET /streams`; logic in `daemons/p2p/terowongan/src/lib.rs` |
| `diagnostics.rs`, `tasks.rs` | `/identity,/config,/connect,/lan,/presence`; heartbeat + maintenance |

If new code knows the **meaning** of a payload, do not put it in Rust: use `mailbox()`/`doc()`/`feed()` from a plugin.

## SDK

- JS `ctx.p2p.{doc,mailbox,topic,feed,contacts,config,blob,signal,presence,lan}`; `topic`/`feed` payloads are base64, `doc`/`mailbox` strings.
- PHP `P2pService`: `feedAppend/feedInventory/feedGet/feedHeads/mailboxSend/docPut/docEntries` + contacts/CA. Feed events arrive via `php artisan p2p:listen` → job → plugin SQLite.
