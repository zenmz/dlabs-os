# Contacts & Directory — `ContactStore`

CRDT contact directory, local-only attributes, nickname flow, transitive contact sync (`contacts.rs`). Related: [`21-liveness-ghost-pruning.md`](21-liveness-ghost-pruning.md), [`22-presence-discovery.md`](22-presence-discovery.md), [`25-relay-store-forward.md`](25-relay-store-forward.md).

## Schema

Flat scalar `contact:{endpoint_id}:{nickname, enc_pubkey, enc_pubkey_sig, updated_at}` at `ROOT` (nested maps conflict when a single-actor doc merges with a foreign one). **Only these four attributes are CRDT**; all are generic, domain-blind transport attributes. `local_name` and `trusted` are LOCAL, never synced.

- **`nickname`**: self-asserted, born in the daemon (`boot.rs::prepare_local`): if `config.presence_name` (override) is empty and no self nickname exists, a random 6-digit default is seeded ONCE and persisted (stable across restarts). Laravel only reads it.
- **`enc_pubkey` (X25519)** is bound to its owner: `enc_pubkey_sig = identity.sign(enc_pubkey_hex)` (ed25519). `ContactStore::enc_pubkey_of(id)` returns the key only if `verify_ed25519(id, sig, enc_pubkey)` passes (fail-closed), closing MITM poisoning through CRDT merge. `upsert_self_enc_pubkey` writes the self pair. Separate X25519 pair per node: [`25-relay-store-forward.md`](25-relay-store-forward.md).
- **Deleting a contact is global, except self.** `DELETE /crdt/contacts/{id}` removes all four attributes and merge spreads it. The self entry is never removed from the local directory: `ensure_own` rewrites it after `sync_receive` applies a change (at most once per session), on `upsert` of self, and at the start of each maintenance tick. `enc_pubkey`/`enc_pubkey_sig` are enforced exactly (other values `warn!` then overwritten); nickname/`updated_at` only if missing (two daemons with one identity would otherwise overwrite each other forever). `DELETE` of self: daemon `400 kontak diri tak bisa dihapus`; Laravel `DELETE /api/p2p/contacts/{self}` → 422 `p2p.contact_self_removal` without calling the daemon. Reason: otherwise a delete from another peer breaks the local E2E mailbox path (the node rejects its own feed events via `is_known` and peers lose its `enc_pubkey`). Deleting X therefore lasts only until X syncs with a node that holds its rewrite.
- **`local_name`**: private override in `local_names.rs` (`local_names.json`), never CRDT (it would leak to the swarm and be spoofable). `PUT /crdt/contacts/{id}/local-name` (empty string = remove); `list_contacts` merges it into each entry.
- **`trusted`**: `bool`, true on evidence of physical meeting (mDNS neighbor or verified QR nonce). LOCAL (`trust.rs`, `trusted_contacts.json`). Existence and trust are separate: contacts from directory bootstrap/gossip/presence-search/manual paste are always `trusted=false`. `upsert_contact` accepts optional `trusted` (default `false`); a `true` claim passes only for a proven mDNS neighbor or valid `qr_nonce`, else `400`.

## Transitive contact sync

Connecting to any one peer exchanges the whole `ContactStore`; merged contacts become sync candidates next tick, so the network grows transitively.

Triggers:
1. **Right after `POST /crdt/contacts`**: spawns `sync_contacts_with_peer` so `enc_pubkey`/`nickname` arrive in seconds (mailbox ECDH needs `enc_pubkey`).
2. **`spawn_maintenance`** (`tasks.rs`) every 60 s, NOT dial-all: (a) contacts with `updated_at` older than `CONTACT_FRESH_MS` (30 days); (b) contacts with `enc_pubkey` still `null` (retried each tick); both capped by `MAINTENANCE_EXPIRED_BATCH`; (c) **epidemic anti-entropy**: random sample of `ANTIENTROPY_SAMPLE_SIZE=4` from ALL known contacts, so changes converge in O(log N) rounds (without it changes to fresh contacts never propagate to unconnected peers); (d) liveness probe (deterministic, probe ≠ sync): [`21-liveness-ghost-pruning.md`](21-liveness-ghost-pruning.md). Failed/offline peers are retried next tick.

**Wire:** `contact-sync` (ALPN `.../contact-sync/1`, incompatible with `/0`) uses Automerge incremental sync (`doc.rs` `sync_generate`/`sync_receive`, multi-round length-prefixed loop in `contacts.rs`): heads/bloom first, then only the delta; equal docs cost a few bytes. Initiator sends first, responder reads first (anti-deadlock); per-read timeout (anti slow-loris); `SYNC_MAX_ROUNDS` cap. Not topic-gated: open to any dialing peer.

Every merge that changes the directory (`sync_contacts_with_peer` or `ContactSyncProto::accept`) emits SSE `contacts` so the FE refreshes without polling.

## Nickname change

DChat Settings → `setPresenceNickname()` writes `Setting p2p_nickname` → `writeDaemonConfig()` (`presence_name` = override) → `POST /config/nickname/refresh` (`diagnostics.rs`): re-reads `presence_name`, writes the self nickname to `ContactStore`, and `push_self_nickname` (`tasks.rs`) pushes contact-sync immediately to **online ∪ pinned ∪ mDNS `lan_neighbors`** (not the whole directory). `lan_neighbors` must be included: mDNS-known peers are not necessarily gossip-connected, so otherwise the new nickname would never reach them. The handler also emits `{type:"identity"}` on SSE.

**Laravel mirror:** the daemon pushes `{type:"identity", endpoint_id, nickname}` on `/events` (snapshot-on-connect); `p2p:listen` copies it to `Setting p2p_effective_nickname`. `P2pService::presenceNickname()` reads: override `p2p_nickname` → mirror → cold-start `GET /identity` (returns `nickname` too).

Limit: no "reset to default". `P2pController::updateConfig` guards `if (! empty($nickname))`, so clearing the override is ignored.

## Automatic removal

Dead contacts are deleted for real by Dust GC once their liveness verdict is old enough and their fail streak is long enough; a named (`local_name`), pinned, online or LAN contact is exempt. The delete is a normal contact delete, so it propagates. Rules and env knobs: [`21-liveness-ghost-pruning.md#dust-gc-permanent-delete`](21-liveness-ghost-pruning.md#dust-gc-permanent-delete).
