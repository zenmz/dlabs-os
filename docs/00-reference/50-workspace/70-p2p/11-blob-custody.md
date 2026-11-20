# Blobs, Custody & `incoming/`

File-transfer routes, custody, and quota/TTL of the `incoming/` blob directory. Route index: [`10-transport-api.md`](10-transport-api.md).

## Routes

| Route | Method | Module | `ctx.p2p` | Notes |
|---|---|---|---|---|
| `/blobs`, `/blobs/{id}` | POST/GET | `blob.rs` | `sendFile/fileUrl` | Known-contact gate. POST **stores locally first, then dials**: unreachable/no-ack is not an error (`200 {ok:false, queued:true, id}`); `502` only for genuine failures. Dial limit `BLOB_DIAL_TIMEOUT` 15 s |
| `/blobs/pull` | POST | `blob.rs` | `pullFile` | Pull `id` from `peer` (sender keeps a copy). Verifies sha256==id. Known-contact gate (ALPN `BLOB_PULL`). Dial 15 s, read `PULL_READ_TIMEOUT` 30 s; dead peer = `502 {"error":"connect: timed out (15s)"}` (FE: `unreachable` → `missing`) |
| `/custody/status` | GET | `custody.rs` | – | `{count, bytes, cap}` |
| `/blobs/status` | GET | `blob.rs` | – | `{count, bytes, cap, local_bytes, local_cap, pinned, ttl_secs}` of `incoming/`; measurement failure → **503**, not `(0,0)` |
| `/blobs/pins`, `/blobs/{id}/pin` | GET/PUT | `blob.rs` | `blobPins/blobPin` | Pin bytes against sweeping; domain-neutral. Unpinning only makes bytes a sweep candidate |

## Custody (`custody.rs`)

`/blobs/pull` makes the SENDER the only byte source. Custody deposits copies with ≤3 contacts so bytes arrive even if the sender never returns (mailbox stops at 400 KB, a blob may be 64 MB).

- **Encrypted for the custodian, metadata included:** bytes are sender↔recipient ECDH X25519 ciphertext (ChaCha20-Poly1305 per 256 KB chunk, `[u32 len][nonce][ct]`); file name + mime sealed in `sealed`. Header stays plain only for who-for-whom, size, expiry. The custodian still sees who-for-whom, exact size, `blob_id`, and deposit time: secret, not anonymous.
- **Anti-replay:** `issued_at` is signed and rejected if older than the TTL **or >5 min in the future**.
- Signature bytes use a **length prefix**, not a `0` separator (re-splitting binary fields would let a custodian strip the seal without breaking the signature).
- **Integrity anchor = sha256 of decrypted PLAINTEXT == `blob_id`**; chunk reorder/drop is caught only here. Never skip it.
- **Push:** the custodian delivers (90 s tick, ≤2 per tick, per-recipient backoff 60 s → ×2 → 6 h; reachable recipients capped at 5 min). Own task, separate from `spawn_maintenance`; housekeeping is a third task (`custody_sweep`) so a long delivery never blocks sweep/evict.
- **3-answer offer before bytes flow:** `1` send · `0` already have (custodian DELETES, success) · `2` busy/quota (retry).
- **Gate deliberately asymmetric:** deposit ALPN requires `remote_id == header.sender` + known contact; delivery ALPN does NOT gate the custodian but checks the **original sender's** ed25519 signature + `is_known(sender)`.
- **Quota with reservation** (before bytes): 64 MB/file, 2 GB total (`P2P_CUSTODY_MAX_BYTES`), 256 MB/sender, 10 per pair, TTL 7 days, LRU evicts oldest, separate 512 MB for local entries (LRU-immune). Promised bytes are reserved (RAII) first, since parallel connections read the same old total.
- **No untimed wire operation:** 30 s idle timeout per read/write + total per-transfer ceiling (`push_to_custodians` runs INLINE; one silent contact would freeze custody).
- **No browser/PHP change:** the receiver writes `incoming/{id}` + `{id}.mime` and emits SSE `file` identical to the direct path (`from` = original sender, `via:"custody"`).
- The sender keeps its own entry (`local:true`) and retries replication every tick until ≥1 custodian accepts.
- Mailbox uses the same "land durably first, SSE only notifies" pattern ([`40-mailbox.md`](40-mailbox.md)).

## `incoming/` directory (`blob_store.rs`)

Almost everything in it is still referenced (DChat `file.id` in CRDT docs, release `artifactHash`, order `proof_blob_id`, local custody sources), so a plain TTL is unsafe. The kernel **cannot scan docs for references** (DChat values are encrypted, `topic_keys` not persisted), so mark-and-sweep is impossible. Instead, **three immunities:**

1. **Local origin:** bytes we uploaded (`POST /blobs`) never face LRU/TTL.
2. **Pin** from the app layer (`PUT /blobs/{id}/pin`).
3. **24 h grace** between landing and the doc/DB referencing it.

- **Bookkeeping = JSON sidecar per blob** (`{id}.meta`: `origin`, `received_at`, `last_access`, `size`, `adopted_at`), since the directory has **five writers** including PHP (`ArtifactStore::materializeToBlobStore()`); mtime/atime cannot hold origin.
- **Legacy blobs are adopted:** without `.meta` → `origin:"unknown"` + `adopted_at`, treated as remote but immune for 14 days. Trap: `custody::file_age_ms` yields age 56 years if mtime is unreadable (TTL deletes at once); `blob_store::mtime_ms` deliberately returns `now` on failure.
- **`last_access` costs zero I/O on render:** touches buffered in memory (`blob_atime`, cap 4096), folded into the sidecar once per tick.
- Ceilings: **8 GiB** total (`P2P_BLOB_MAX_BYTES`) with **2 GiB** for local origin (without a separate cap the sweeper churns); TTL **180 days** (`P2P_BLOB_TTL_SECS`, `0` = off); tick 300 s (`P2P_BLOB_TICK_SECS`); `P2P_BLOB_GRACE_MS`/`P2P_BLOB_ADOPT_GRACE_MS` exist for e2e.
- **PHP pin writers:** `ReleasePublishService` (after materialize), `ArtifactFetcher` (verified bytes), `MirrorDirectory::advertise`. Blobs with no write point (seller payment proof, legacy) are covered by `php artisan p2p:blob-pins:sync`, run once at `p2p:listen` boot (no cron). `--prune` defaults OFF.
- What may vanish: old, unopened attachments from others; DChat treats that as normal (`lib/blobs.js`: `missing` + re-pull from author).
- Proof: `dchat-transport-e2e.sh --only=kuota`.
