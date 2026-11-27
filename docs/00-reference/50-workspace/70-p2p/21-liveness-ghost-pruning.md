# Liveness & Ghost Pruning

Hides dead peers ("ghosts") at read time without destroying data (`liveness.rs`, `liveness.json`). Contact model: [`20-contacts-directory.md`](20-contacts-directory.md).

The filter must NOT use `updated_at`: it is the time of a **content** change, not last-seen, so a ghost from this week is always "fresh". `CONTACT_FRESH_MS` is only for choosing sync targets.

## Local store `liveness.json`

Not CRDT (same pattern as `pins.rs`/`trust.rs`/`local_names.rs`): "I last reached X at t" is one-sided; syncing it would let ghosts be resurrected by an old `last_ok` and let a malicious peer raise others' `fail_streak` (spoofable). Per endpoint_id: `first_seen_ms`, `last_ok_ms`, `last_probe_ms` (sweep order key), `fail_streak`.

## Predicate

```
is_stale = grace_elapsed && !fresh_evidence && fail_streak >= fail_streak_min
```

Hidden only if `is_stale` AND not self, not `trusted`, not `pinned`, not online. Never-seeded entries count as in grace → shown. It requires `fail_streak` (positive evidence of death), not mere absence of `last_ok`: otherwise our own infrastructure failures would hide live contacts en masse. At N=5000 random sampling (4/tick) covers all contacts in ≈7.4 days, beyond the 24 h TTL; unprobed contacts have `fail_streak == 0` and stay visible, degrading to "show all".

## Evidence sources

| Source | Location |
|---|---|
| contact-sync outbound success | `tasks.rs` `sync_bounded` |
| contact-sync inbound (`conn.remote_id()`) | `contacts.rs` `ContactSyncProto::accept` |
| mailbox / signal / blob inbound | `mailbox.rs`, `signal.rs`, `blob.rs` |
| pin keep-alive pong | `tasks.rs` `record_pin_link` |
| 5-minute ghost probe (**success only**) | `tasks.rs` `reap_ghost_presence` |
| `NeighborUp` / gossip bytes arrived | `fabric.rs` `presence_up` |
| mDNS announce | `tasks.rs` `spawn_mdns_bridge` |
| dedicated liveness probe | `tasks.rs` `probe_liveness` |

Inbound hooks cover peers that are alive but undialable (symmetric NAT); `remote_id()` is cryptographic proof. **Not evidence:** `online_peer_ids()` alone (lies both ways), `updated_at`, presence in `/presence/list`.

## Probe pass (`spawn_maintenance`)

Candidates = contacts minus (pinned ∪ online), ordered by `last_probe_ms` ASC (deterministic round-robin), `LIVENESS_PROBE_BATCH=8`/tick, concurrency 4, timeout 8 s, via `ping_conn()`/`PING_ALPN`.

`fail_streak` records OUR dial failures, so:
1. **"Our network is dead" guard:** a tick with no liveness evidence AND no online peer is discarded, not turned into a verdict.
2. **`reap_ghost_presence` only adds LIVE evidence, never `mark_fail`:** otherwise inbound-only peers would always have a full streak and be hidden once removed from `online_peers`.

The tick exits early if the contact list is empty (a transient `list()` error would make `retain_known(∅)` wipe the map). `seed_known`/`retain_known`/`flush` run **only** in this tick, never from a GET handler (unpersisted seed = grace never expires; persisted = GET writes disk).

## Thresholds: env vars, NOT config.json

`P2pService::writeDaemonConfig()` rewrites `config.json` with exactly four keys (`relay_url`, `presence_url`, `presence_name`, `trusted_ca_pubkeys`); extra fields would be erased at every `p2p:listen` boot.

| Env | Default | Test |
|---|---|---|
| `P2P_LIVENESS_TTL_MS` | 86400000 (24 h) | 120000 |
| `P2P_LIVENESS_GRACE_MS` | 21600000 (6 h) | 30000 |
| `P2P_LIVENESS_FAIL_STREAK` | 3 | 2 |
| `P2P_LIVENESS_HIDE` | 1 (`0` = collect evidence, do not hide) | 1 |

Effective values are logged at boot (`liveness policy aktif`); `docker-compose.yml` forwards all four (`x-liveness-env`).

## Dust GC (permanent delete)

Hiding is reversible; Dust GC is the only path that deletes a contact. It runs at the end of the same 60 s maintenance tick (`tasks.rs::gc_dead_contacts`), removes at most `MAX_GC_PER_TICK = 20` contacts per tick (oldest `last_ok_ms` first, then `first_seen_ms`, then id — a deterministic drain that bounds churn under a clock or network anomaly), and writes Automerge delete tombstones through `ContactStore::remove_many`, so a peer that still holds the contact applies the delete on the next contact sync instead of resurrecting it.

| Exempt (never deleted) | Why |
|---|---|
| self | — |
| online peers, LAN neighbors | reachable right now |
| pinned contacts | the owner asked to keep them |
| contacts with a `local_name` | the owner named them |

Trusted is **not** an exemption: LAN mDNS auto-trusts peers, so dead test nodes would otherwise live forever.

Eligible needs all of: `gc_enabled`, `fail_streak >= gc_fail_streak_min`, grace elapsed after the last live proof, and dead by TTL — `last_ok_ms > 0` uses `gc_ttl_ms`, a contact never seen alive uses `gc_never_ok_ms` from `first_seen_ms`. The predicate is `liveness.rs::is_gc_eligible` (pure); the exemptions live in the caller, which reads `online_peer_ids`, `lan_neighbors`, pins and `local_names` first.

| Env | Default | Meaning |
|---|---|---|
| `P2P_GC_ENABLED` | 1 | `0` = never auto-delete |
| `P2P_GC_TTL_MS` | 1209600000 (14 days) | dead after the last success |
| `P2P_GC_NEVER_OK_MS` | 172800000 (48 h) | dead after first sight, never reached |
| `P2P_GC_FAIL_STREAK` | 10 | minimum consecutive `fail_streak` |

A failed `contacts.save()` leaves the store unchanged for that batch. `contacts.rs::auto_delete_propagates_to_peer_via_sync` covers A deleting, B and C receiving the tombstone, and no resurrection.

## API

- `GET /crdt/contacts` and `GET /crdt/contacts/search` use the **same** predicate and accept `include_stale=1` (mark `"stale": true` instead of hiding).
- `list_contacts` adds `last_ok`, `first_seen`, `fail_streak`, `stale`. `stale` is a verdict, still reported when `P2P_LIVENESS_HIDE=0`.
- **Laravel `P2pService::listContacts()` defaults `include_stale = true`; do not flip.** It is a decision predicate (`OrderMessenger::send()`, `ResolvesFeedBootstrapMembers`, `SearchRanker`/`ReputationScorer`); filtering would make offline sellers "not contacts" and break store-and-forward. Only `P2pController::contacts()` (display) filters.

## Lock rule

`liveness` is a **leaf lock** (`tokio::sync::Mutex`: wrong order = silent hang). Take it last; `Visibility::build` uses take→clone→drop. `mark_alive` is called outside the `contacts` guard (`sync_bounded`) and outside the `online_peers` guard (`presence_up`). Pruning is non-destructive: no tombstones (spoofable, cause ping-pong); any liveness proof makes the contact reappear.
