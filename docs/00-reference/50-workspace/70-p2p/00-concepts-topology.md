# Concepts & Topology

Peer=daemon, dial-by-key, CRDT convergence, topic subscription rehydration. Routes: [`10-transport-api.md`](10-transport-api.md).

No central server: each machine is an equal **peer** storing its own data and syncing directly.

## Peer = daemon, not browser

The browser talks only to the local daemon (`127.0.0.1:3040`, SSE + HTTP); `p2pd` is the [iroh](https://www.iroh.computer) citizen, since browsers cannot accept inbound connections.

```mermaid
flowchart LR
    BA[Browser A] -->|SSE + HTTP| DA[p2pd A] --> STA[(CRDT store)]
    BB[Browser B] -->|SSE + HTTP| DB[p2pd B] --> STB[(CRDT store)]
    DA <==>|"dial-by-key EndpointId<br/>gossip / sync / blob"| DB
    DA -. strict NAT .-> RELAY[iroh-relay + coturn]
    DB -. relay .-> RELAY
```

## Dial-by-key

Peers are dialed by **public key** (`EndpointId`, ed25519): iroh discovers addresses (pkarr/DNS, preset N0), hole-punches, else falls back to relay. One `Router` serves several ALPNs ([`10-transport-api.md`](10-transport-api.md)); all events arrive over one SSE `GET /events`. A topic = 32-byte hex; the daemon never interprets it.

## Convergent state

Each peer holds its own **Automerge CRDT** copy (offline-first, merged to peers). For **independent** peers (no shared genesis):

- **Flat-scalar:** each datum = one scalar at `ROOT`; no nested objects (nested `put_object` at the same key conflicts and one side loses).
- **Catch-up:** on `NeighborUp` both sides exchange full snapshots and complete each other.

## Topic subscriptions live in MEMORY

`node.topics` (gossip registry) is not persisted. **Rehydration from disk:** `docs/*.automerge` for doc topics, `feed/{feed_id}/` for feeds (`tasks.rs` `resubscribe_missing_topics`). Every subscribe **must leave a disk trace even before any event** (`doc.rs` writes an empty `.automerge`, `feed.rs` calls `ensure_feed()`). The scan runs at boot **and** every `spawn_gossip_health` tick, because a dead reader removes its own entry.

Without rehydration the failure is silent: a restarted node stops broadcasting its appends, rejects gossip, and answers catch-up empty, while **mailbox keeps working** (it dials per message).

- `GET /topics`: the only window into the subscription registry.
- `spawn_gossip_health` (5 min) re-installs **missing** subscriptions, then `join_peers` topics with **zero neighbors** (`NeighborDown` alone triggers nothing).
- **A subscribe with bootstrap is never a no-op:** `ensure_subscribed` re-dials bootstrap and pulls catch-up over ALPN.
- **Catch-up does not depend on gossip:** `catch_up_with` pulls via `FEED_SYNC`/`MERGE_SYNC`, 15 s per dial, 8 process-wide slots, online peers first then the rest shuffled.
- **A dead reader removes its own entry**, guarded by a generation marker so it cannot remove its replacement's.
- `feed_append` returns `broadcast: false` if the topic is not subscribed.
