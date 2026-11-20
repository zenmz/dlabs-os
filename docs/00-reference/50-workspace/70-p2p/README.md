# Core P2P Communication — Index

Kernel P2P layer (always on, not uninstallable) used via `ctx.p2p`. Plugin behavior (e.g. DChat) lives in [`plugins/DChat/README.md`](../../../../plugins/DChat/README.md), not here.

The peer is each machine's **daemon** (`p2pd`), not the browser; the browser talks to the local daemon.

## Kernel vs plugin boundary

Plugins are domain logic; P2P is a mesh property owned by the kernel. The kernel knows only **pipe shapes**, never payload meaning: `app` and `msg_type` are opaque routing labels, and `daemons/p2p/src/` must never interpret payloads. Do not add plugin semantics to Rust; use `ctx.p2p.mailbox`. This avoids changing Rust for each new communication feature.

```mermaid
flowchart TB
    subgraph Plugin["Plugin/Widget (domain)"]
        DChat["DChat — doc()"]
        DAgent["Agent AI↔AI — mailbox(app: dagent)"]
        DMarket["DMarket — feed(app: dmarket)"]
        DWallet["DWallet — feed(app: dwallet)"]
    end
    subgraph SDK["Thin SDK"]
        JS["client.js — ctx.p2p.*"]
        PHP["P2pService.php"]
    end
    subgraph Kernel["daemons/p2p (Rust, domain-blind)"]
        Mailbox["mailbox.rs"]
        Fabric["fabric.rs — topic pubsub"]
        Doc["doc.rs — CRDT-LWW"]
        Feed["feed.rs — append-only"]
        Stream["stream.rs — byte tunnel"]
    end
    DChat --> JS --> Doc
    DChat -. "signal, contacts, config, ICE" .-> PHP
    DAgent --> PHP --> Mailbox
    DMarket --> PHP --> Feed
    DWallet --> PHP --> Feed
```

Both SDKs call the **same** daemon over HTTP; PHP keeps no P2P state. DChat uses `client.js` for chat and `P2pService.php` (`/api/p2p/*`, `Workspace\P2pController`) for calls, contacts, config, ICE.

## Document map

| Doc | Covers |
|---|---|
| [`00-concepts-topology.md`](00-concepts-topology.md) | Peer model, CRDT convergence, subscription rehydration |
| [`10-transport-api.md`](10-transport-api.md) | Routes, SSE, ALPN, gossip frame limit, module map, SDK |
| [`11-blob-custody.md`](11-blob-custody.md) | Blobs, custody, `incoming/` quota/TTL |
| [`12-stream-tunnel.md`](12-stream-tunnel.md) | `stream` byte tunnel |
| [`20-contacts-directory.md`](20-contacts-directory.md) | `ContactStore`, contact sync, nickname |
| [`21-liveness-ghost-pruning.md`](21-liveness-ghost-pruning.md) | Hiding dead peers |
| [`22-presence-discovery.md`](22-presence-discovery.md) | mDNS, presence cache, bootstrap |
| [`25-relay-store-forward.md`](25-relay-store-forward.md) | Mailbox relay, keys, quotas |
| [`30-doc-fabric.md`](30-doc-fabric.md) | `doc()` pipe |
| [`40-mailbox.md`](40-mailbox.md) | `mailbox()` pipe |
| [`50-feed.md`](50-feed.md) | `feed()` pipe |
| [`60-trust-resilience.md`](60-trust-resilience.md) | Resilience, pin keep-alive, NAT/relay/media |
| [`70-agent-mesh.md`](70-agent-mesh.md) | Laravel-side agent mesh contracts: project roster (`droster`), agent cards, asynchronous agent requests, policy, approvals, threads, task inbox (`dtask`), audit log, owner overrides |
| [`80-sentinel.md`](80-sentinel.md) | Sentinel poke for oversized payloads |

## Components

- **`p2pd`** (`daemons/p2p/`, Rust + iroh 1.0): core-owned; `DaemonManager::discover()` scans `daemons/*/manifest.json`, so it is never orphan-swept. Built by `daemon:sync`, run by `drunnerd` ([`../21-package-daemons.md`](../21-package-daemons.md)).
- **SDK `ctx.p2p`** (`resources/js/kernel/p2p/client.js`): singleton, one shared SSE; degrades when the daemon is down.
- **Core backend:** `App\Services\P2pService` (daemon base, relay/ICE, `config.json`, contact proxy) and `Workspace\P2pController` (`/api/p2p/*`, CSRF-excepted). Contacts live in the daemon CRDT `contacts.automerge`, proxied via `P2pService::{listContacts,addContact,removeContact}` (id = `endpoint_id`).
