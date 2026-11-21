# `mailbox()` Pipe — Point-to-Point

Send ONE opaque payload to ONE recipient. Routes: [`10-transport-api.md`](10-transport-api.md). Relay/keys/quotas: [`25-relay-store-forward.md`](25-relay-store-forward.md). Background: [P2P as Mesh Fabric §8](../../../10-planning/30-p2p-mesh-fabric.md#6-ctxp2pmailbox-generic-point-to-point-mailbox-implemented).

`ctx.p2p.mailbox` is the official point-to-point standard: any plugin sending an opaque payload to one peer MUST use it, not a private ALPN/wire (one consolidated encrypted transport instead of a protocol per plugin).

## Contract

- **`mailbox.rs`:** Rust never knows the meaning of `app`/`type` (labels only, never branch conditions).
- **ALPNs:** `dlabsos/p2p/mailbox/0` (direct dial, one bidirectional send+ack) and `dlabsos/p2p/mailbox-relay/0` (store-and-forward fallback).
- **Two ciphertext forms:** `Vec<u8>` via serde_json is a number array (~4 wire bytes/byte), so with a 512 KB read cap payloads above ~120 KB would fail `read_to_end`. Payloads ≤100 KB use `ciphertext`; larger use `c64` (base64, ~1.34×); envelope cap 2 MiB (`MAX_PAYLOAD_BYTES` 400 KB). The signature covers the **raw** ciphertext for both forms. An old peer reads empty `ciphertext` and fails cleanly at signature verification.
- **Crypto:** ECDH X25519 + ChaCha20-Poly1305, signed with the ed25519 transport identity. `sender_enc_pubkey` is part of `signing_bytes` (no MITM swap). `app`/`type`/`id`/`payload` are inside the encrypted plaintext (relay proxies see nothing).
- **Idempotency:** dedupe `(app,id)` at the final recipient (`SeenSet`, FIFO evict at `MAX_SEEN_ENTRIES=4096`), persisted in `mailbox_seen.json` (`atomic_write`), so restart does not reset dedupe.
- **Retry:** failed direct dial → stored locally + deposited with ≤3 swarm contacts; a periodic tick retries.
- **Durable landing (`mailbox_inbox/`):** a deposit is written to disk **before** dedupe is marked and before SSE: order `verify → decrypt → seen.contains (READ only) → inbox.insert → seen.insert_if_new → emit`, which **must not be swapped** (marking first then dying loses the message and the sender's resend is answered "duplicate"). A write failure replies **error**, so the sender's retry still works. Stored content is plaintext (`app`/`msg_type`/`id`/`payload`/`sender`).
- **Inbox quota: reject, never evict.** 50 MB total + 5 MB per sender; a deposit that does not fit gets an error (sender holds its outbox, TTL 7 days, retries each tick). Evicting would let anyone flush legitimate undelivered orders/licenses with junk. File name `{16 hex of sender}-{sha256(app\0id)}.json` (sender prefix = quota from metadata; hash keeps plaintext `app`/`id` off paths). **First landing wins**: later writes for the same `(app,id)` do not overwrite (another sender could reuse an evicted `(app,id)`). TTL follows `ttl_secs` (cap 7 days), swept in the maintenance tick with orphan `.tmp`.
- **Endpoints:** `POST /mailbox/send {recipient,app,type,id,payload}` (fire-and-forget; confirm via `delivered` on topic `mailbox:{app}:{id}`), `GET /mailbox/status` (outbox count + `inbox_pending`), `GET /mailbox/inbox?app=&limit=` (oldest first), `POST /mailbox/ack {app,id}` or `{items:[…]}` (removes from inbox, does **not** touch `SeenSet`). `delivered` fires on direct and retry/proxy success, only on the original sender node.
- **Frame:** `{type:"mailbox", app, msg_type, id, payload, sender}`. The SSE `mailbox` event carries a **verified `sender`**: `verify_signature()` checks against `wire.sender`, and the proxy path rejects `from != wire.sender`, so the P2P kernel's cryptography prevents sender spoofing at the web layer. Consumers gating on sender (e.g. DChat package offers) **must** use this field, never a value inside `payload`. The `p2p:listen` drain forwards the same `sender` from the durable entry (guard: `tests/Feature/Console/P2pListenDrainSenderTest.php`).
- **SDK:** `ctx.p2p.mailbox(app)` → `{ send(recipient,type,id,payload), on(cb) }`.

## At-least-once, not exactly-once

Dedupe is persisted but FIFO-evicted, so a relay proxy holding a valid blob (up to 7 days) can redeliver after its `(app,id)` entry is evicted. `id` must be unique per message **event/state**, not per entity (do not reuse `order-1` for "created" and "paid"). Plugins must be idempotent by their own `id`.

## Consumers need a server-side listener

`/events` is a broadcast bus without memory: a message landing with no subscriber vanishes (before the inbox, `SeenSet` marked it seen and the sender's resend was dropped). `php artisan p2p:listen` is a separate OS process and can be unconnected for seconds to minutes; a `Lagged` stream drops events (reported as a `lagged` frame).

**Rule: every mailbox consumer must have a server-side listener (PHP/daemon). Browser-only listeners are forbidden**, or messages are lost while the desktop tab is closed. `p2p:listen` acknowledges the inbox for ALL apps.

`p2p:listen` drains through two paths, both required:
1. **Drain** `GET /mailbox/inbox` before connecting SSE, on every reconnect, and on every `lagged` frame (the connection is alive then, so reconnect-only draining would not fire): replay each entry through `P2pInboundEvent` (frame identical to SSE), then ack **one by one** (a drain can be long, e.g. `HandleAgentQuery` calls an LLM; a crash must not replay processed entries).
2. **SSE path:** every deposit is written to the inbox, so `handleFrame()` acks each `mailbox` frame; otherwise the inbox piles up to the 7-day TTL and each reconnect replays old queries and pushes order transitions back.

**Package install reloads the listener.** Mailbox listeners are registered in package service providers, but `p2p:listen` booted before the package existed, so its frames would be drained and acked with no handler, silently. `PluginLifecycle::steps()` has an `optional` step `php artisan p2p:listen-reload` (`app/Console/Commands/P2pListenReload.php`), trying supervisor → launchd and staying quiet if neither exists.

Limits: (a) ack follows a non-throwing `event()`, but most listeners swallow their errors, so failures are still acknowledged; retention-on-failure needs a failure signal that does not exist yet. A listener that throws on the drain path (agent-mesh listeners rethrow database and transport errors on purpose) leaves its item un-acked for the next drain; once the same item has failed at least `P2pListen::MAX_ITEM_FAILURES` (5) times and for at least `PARK_AFTER_MINUTES` (60), it is stored in `p2p_mailbox_dead_letters` (app, id, msg_type, sender, payload cut to 64 KB with `payload_truncated`, error, failures, first and parked time; kept 30 days, pruned by the agent-mesh sweeper), reported, and acked, so one frame that always fails does not replay forever. Database and connection errors, also when wrapped as the previous exception of another, never park an item (they mean this node is broken, not the frame); if the dead letter cannot be stored the item stays in the inbox. (b) The drain has **no `app` filter**, so a browser-only plugin would see entries acked before its tab opens (the inbox is the safety net for the PHP layer).
