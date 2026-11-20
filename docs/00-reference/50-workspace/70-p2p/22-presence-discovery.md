# Discovery — mDNS, Presence Cache, Directory Bootstrap

How a node finds first contacts. Contact model: [`20-contacts-directory.md`](20-contacts-directory.md).

Adding a contact stays manual (exchange a 64-hex `endpoint_id`); these layers are additive. LAN mDNS always runs. Presence is **on by default**: `config/p2p.php` `presence_url` defaults to the self-hosted KV server `http://dietnyaman.co.id:8084` (Node.js + Redis/Valkey); clear it (Setting/UI) to disable heartbeat. The Cloudflare Worker (`presence.dlabs.id`) is retired because heartbeats exhausted its free-tier daily write quota. Heartbeat interval: 1 hour (`HEARTBEAT_INTERVAL`, `tasks.rs`).

## mDNS + bridge to `ContactStore`

iroh 1.0 has no bundled mDNS; `setup_mdns` (`boot.rs`) installs `MdnsAddressLookup` (crate `iroh-mdns-address-lookup`) into `endpoint.address_lookup()` additively. `spawn_mdns_bridge` (`tasks.rs`) consumes `DiscoveryEvent::{Discovered,Expired}`. `GET /lan/neighbors` exposes the in-memory `lan_neighbors` table. The daemon broadcasts `Setting user_display_name` as mDNS `UserData` (needs a daemon restart to change).

Each `Discovered` also triggers `sync_contacts_with_peer` (best-effort), so LAN contacts enter `ContactStore` independent of the presence server and boot-config races. Anti-spam: `MDNS_REDIAL_WINDOW` 5 min, skip fresh contacts (`enc_pubkey` resolves), `MDNS_SYNC_CONCURRENCY`. Bridge contacts get **`trusted=true`** (LAN = physical meeting; gate `via_mdns` in `upsert_contact`), LOCAL only.

## Presence cache

The daemon heartbeats `{endpoint_id, handle}` every hour; entries expire server-side (rotating cache, not a directory).

- **Interval and server TTL change together**: TTL must exceed the interval with buffer (Worker used 90 min = 1.5×). Hourly because quota-limited KV breaks at 60 s (2 puts per heartbeat).
- **Open heartbeat service**: anyone may heartbeat, no access control (presence only reflects public online existence; verification cost is not worth it). Only guard: KV key = caller's own `endpoint_id`.
- `GET /presence/search?handle=` on the daemon proxies to the server.
- `GET /presence/list` (server): active entries, `handle:*` index keys filtered, capped at 200; called directly by `spawn_directory_bootstrap`, no daemon proxy.
- mDNS names and presence handles are self-asserted; identity is verified by the iroh handshake.

**Config:** `presence_url` is the only settable field (`P2pService::presenceUrl()/setPresence($url)`, `GET/PUT /api/p2p/config`); no `presence_enabled`. Re-read every heartbeat tick (no restart). `presence_name` in `config.json` = user override only (`Setting p2p_nickname`); the heartbeat handle = override OR the self nickname in `ContactStore`, so presence does not wait for Laravel.

- `config.json` is seeded at boot by `p2p:listen` (`P2pListen::handle()` calls `writeDaemonConfig()` once at start).
- `PRESENCE_RETRY_INTERVAL` (5 s) polls `Settings::load()` only while `presence_url` is empty. Short-retry happens only before any POST attempt; a failed POST sleeps fully (never hammers a down server).

## Initial directory bootstrap

`spawn_directory_bootstrap` (`tasks.rs`, `boot.rs::run()`) runs ONCE per process:

1. If `ContactStore` already has a peer, `return` (deleting `contacts.automerge` re-arms it).
2. **Wait for `presence_url`, event-driven, no time limit:** wait on `Node.config_ready` (`Notify`, fired by `POST /config/nickname/refresh` right after `writeDaemonConfig()`) OR poll every `PRESENCE_RETRY_INTERVAL` (lost-wakeup net). Laravel may write config 18–130+ s after p2pd boots, so any fixed budget would leave heavy-boot nodes never bootstrapped. If `ContactStore` fills meanwhile (mDNS/manual), it self-cancels. Cost if presence is never configured: a 5 s disk-read poll, no network.
3. `GET {presence_url}/presence/list`. KV candidates are only connect targets, never written directly to `ContactStore`.
4. Up to 10 candidates in parallel (`JoinSet`), each via `sync_contacts_with_peer` under a 15 s timeout; contact data is purely the CRDT merge result (KV lacks `enc_pubkey`).
5. A candidate >3× the median finished duration (checked every 1 s) with candidates remaining is `abort()`ed and replaced.
6. Stops when the pool is exhausted or a 2-minute budget is hit.

Sync is two-way, so the new node also enters the candidate's `ContactStore` (the way to "register in the global directory"). Bootstrap contacts are exist-only (`trusted` empty).

## Periodic discovery

Bootstrap stops once any contact exists, so clusters sharing one `presence_url` could never meet. `spawn_directory_discovery` (`tasks.rs`) loops every `DIRECTORY_DISCOVERY_INTERVAL` (6 h):

1. Skip if `ContactStore` is empty (bootstrap's domain).
2. `GET {presence_url}/presence/list`, keep candidates NOT in `ContactStore` and not self (maintenance refreshes known contacts; no overlap).
3. Dial at most `DISCOVERY_NEW_BATCH` (5) via `sync_bounded`; the rest spreads transitively via contact-sync or the next tick.

Constants are named and commented in `tasks.rs`.

## Rejected alternatives

- Cloudflare Worker KV as presence transport — free-tier daily write quota exhausted by heartbeats.
- Access control on the presence heartbeat service — verification cost outweighs the value of public online presence.
