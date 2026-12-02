# `doc()` Pipe — Generic Document Fabric

Per-topic CRDT key-value space (`ctx.p2p.doc`) the kernel never interprets. Routes: [`10-transport-api.md`](10-transport-api.md). Concepts: [`00-concepts-topology.md`](00-concepts-topology.md). Plan: [P2P as Mesh Fabric](../../../10-planning/30-p2p-mesh-fabric.md).

An authoritative ledger is **not** built directly on the raw CRDT `DocStore`: validity is decided by signature, sequence, and capability ([`50-feed.md`](50-feed.md)).

## Mechanics

- **`DocStore`:** flat-scalar KV over `ROOT`: `put`/`delete`/`entries`. Values are opaque (JSON strings via the SDK). Field-level concurrency via sub-keys (`task:1:status` vs `task:1:assignee`, LWW per field).
- **Wire:** gossip `DocOp{key,value?,op}` (`put`|`delete`) per topic; catch-up via generic ALPN sync. `merge_and_emit` diffs keys and emits SSE `change` `{topic,key,value?,op}`.
- **Endpoints:** `POST /docs {topic,members}` (join), `/docs/put`, `/docs/put_many {topic,entries:[{key,value}]}`, `/docs/delete`, `/docs/forget {topic}`, `/docs/key`, `GET /docs/entries?topic=`, `GET /docs`. The browser talks directly to the daemon. **No value size limit is enforced** (no `MAX_DOC_VALUE`).
- **SDK:** `ctx.p2p.doc(topic)` → `{ join(members), put, putMany, del, forget, get, entries, subscribe(cb) }`; `entries()` returns a parsed `{key: value}`.
- **Package guest hostcalls (`p2p.wit` / `dlabs_plugin_sdk::capabilities::p2p::doc`):** `join(topic, peers)`, `put(topic, key, value)`, `put_many(topic, entries)` (chunked at 100 entries), `delete(topic, key)`, `entries(topic)`, `set_key(topic, peer, key_hex)`, gated by `permissions.p2p`. `doc-join` records `topic -> slug` in core SQLite table `p2p_doc_topics` (dropped on package uninstall); `P2pInbound` delivers `type: "change"` frames to the owning package's `p2p.inbound` event handler and retains failed deliveries for replay on `drain()`.
- **`TopicMode` invariant:** one kind per topic per process life, enforced in `join_*` and on put/send; the per-ALPN sync gate is also per kind.
- Subscribe is runtime state, not persisted; see resubscribe below.

### `put_many`

Wire = full snapshot per write, so N `put`s serialize N growing snapshots (quadratic). `put_many` batches into ONE `write_and_broadcast`. **Limit 100 entries/call**, set by the event bus: one `change` event per key in a loop without `await`, while `node.events` is `broadcast::channel(512)`; a larger batch makes `/events` subscribers `Lagged` and lose the whole burst unrecoverably. It also keeps the single `node.docs` mutex from being held long. `doc_put` wraps it.

### `forget` — LOCAL per-topic delete

Peers keep their copies. Skipping any step revives the doc silently:
1. Mark `node.forgotten` (gates merges that passed the subscription check).
2. Drop the store from memory and delete `{topic}.automerge` (also stops resubscribe-from-disk).
3. Remove the gossip subscription AND cancel its reader via `node.topic_readers` (dropping only `GossipSender` is not enough).
4. Forget the topic key.

`join_doc` and any local write lift the `forgotten` gate; `join_doc` lifts it **twice** (before and after `ensure_subscribed`): the first keeps proactive catch-up from being rejected, the second survives a `forget` landing during that await (else the join ends "subscribed but gated" and the FE never re-joins). Blob bytes are not deleted (content-addressed). Known limit: a local write exactly concurrent with `forget` can recreate the doc (one new message, not old history).

### `disiarkan` in write replies

`/docs/put`, `/docs/put_many`, `/docs/delete` return `disiarkan: true|false`. `false` = saved on disk but not broadcast (topic not subscribed); recovered by `resubscribe_missing_topics` (5-minute tick). The consumer decides whether a "sent" tick is deserved.

### Loading does NOT create the file

`DocStore::load_or_create` must not call `save()`: merely reading a topic (`GET /docs/entries?topic=<any>`) would leave an empty `{topic}.automerge`, which resubscribe-from-disk later subscribes to, reviving forgotten history. Callers that want the file (`join_doc`, `ContactStore`) call `save()` explicitly. Guard: test `memuat_doc_tak_membuat_berkasnya`.

### Resubscribe from disk (`resubscribe_missing_topics`, `tasks.rs`)

At boot AND every `spawn_gossip_health` tick, each `{topic}.automerge` in `docs_dir` missing from `node.topics` is re-`ensure_subscribed` (bootstrap dials all known contacts); periodic because a dead reader removes its own entry. Without a prior `addContact()` between peers, gossip finds peers much slower (~minutes vs seconds).

## Per-topic value encryption

The kernel stays blind to meaning; it only knows "this topic is encrypted".

- **`POST /docs/key`** (`doc.rs::set_doc_key`): in-memory `node.topic_keys` (topic hex → **list** of 32-byte keys; re-set by the FE on each conversation open). A list because rotated topics keep old messages under old keys. The last registered key encrypts; all are tried to decrypt. `MAX_TOPIC_KEYS = 64` (drops oldest) and **must equal** the consumer's history limit (DChat `lib/groups.js::MAX_KEYS`), else keys beyond the kernel's limit can never open anything. Forms:
  - `{topic, peer}` → 1:1: ECDH X25519 from the peer's verified `enc_pubkey` (`enc_pubkey_of`, [`20-contacts-directory.md`](20-contacts-directory.md)); both sides derive the same key.
  - `{topic, key_hex}` → group: random symmetric key from the caller.
- **Marker** `\x01dlenc1:{hex(nonce)}:{hex(ciphertext)}` (ChaCha20-Poly1305). Plaintext JSON never starts with `\x01`, so unmarked = legacy plaintext (mixing is safe).
- **Flow:** `doc_put` encrypts before save+broadcast but emits plaintext to local SSE; `doc_list_entries` and `merge_and_emit` decrypt on serve/emit. Marked with no key yet → returned as is (self-heals once the FE sets the key).
- **Groups:** DChat generates a random 32-byte `keyHex` per group (`groups.js::genGroupKey`) and registers it via `setDocKey(topic,{keyHex})` in `ensureJoined`/`open`. It travels in the group invite (`dchat:invite:`, a 1:1 mailbox message already ECDH-encrypted); the receiver's `upsertGroupByTopic` stores it idempotently. Key metadata stays plaintext.

## Rejected alternatives

- Authoritative ledger storage directly on the raw CRDT `DocStore` — a local attacker or peer could win manipulation via one-sided CRDT merge rules.
