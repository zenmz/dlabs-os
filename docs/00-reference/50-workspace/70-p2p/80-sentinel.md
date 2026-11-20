# Sentinel Poke — Oversized Payload Propagation

`daemons/p2p/src/sentinel.rs` (+ `fabric::handle_sentinel`/`broadcast_sentinel`). Frame limit: [`10-transport-api.md`](10-transport-api.md) §Gossip frame limit 4096.

## Problem

A payload ≥ `GOSSIP_PAYLOAD_LIMIT` cannot be broadcast (`write_frame` rejects it and the write error drops the neighbor connection for **all** topics). The fallback, targeted push to `online_peers ∪ topic_members` (cap 8), does not propagate: members unknown to the writer wait for the next `NeighborUp` (on an 8-peer chain, 8 KB reached 6 of 7).

## Shape

Only a ~190-byte **notification** travels by gossip:

```
DLSENT1\n{"v":1,"m":"doc","t":"<topic>","f":"<writer endpoint_id>","g":"<16 hex>","ts":…}
```

- `f` = the **writer**, not the forwarder (`delivered_from`).
- `g` = generation (doc snapshot fingerprint / feed `event_id`); duplicates are dropped **without dialing**.
- `m`/`t` validated against the local reader; `ts` outside ±60 s dropped.

The receiver pulls via existing merge-sync/feed-sync (request/response, so "`finish()` ≠ received" does not apply).

## ALPN stays `/0`

Old peers treat the sentinel as payload and fail safely:

- **MergeDoc:** `'D'` is not the automerge magic → `AutoCommit::load` fails → `warn!`. That no partial change is applied is proved by `doc::wire_tests::merge_gagal_tak_menerapkan_perubahan_parsial`, the **gate** of this design (if red, move the sentinel to its own ALPN, like `contacts.rs` `/1`).
- **AppendFeed:** not JSON → `ingest_gossip` silently returns.
- **Ephemeral:** the only path forwarding raw payload to `/events`, so the sentinel is stopped in `topic_reader`; `/topics/publish` **rejects** payloads starting with the marker.

## Amplification control

| Layer | Value | Why |
|---|---|---|
| generation dedupe | — | same copy via several neighbors, zero dials |
| debounce per (topic, writer) | 3 s | a pull fetches CURRENT state |
| jitter before dial | random 0–1.5 s | plumtree spread in a small swarm < 300 ms |
| dial quota | `catch_up_slots` (8) | same semaphore as catch-up and push |

Plus a writer-side brake (1 s per topic).

**No layer may DROP a poke:** held pokes are **scheduled** (one schedule per pair, latest generation), and a failed pull **forgets its marker**. The write that is truly lost is the **last before silence**; the kernel has no periodic anti-entropy.

## Gate

The sentinel is **not signed**. The receiver acts only on pokes whose `f` is known, plus dedupe/debounce/TTL/token bucket/dial quota. The gate applies to **`f` (the dial target)**, not the forwarder, so a forged poke cannot make us dial strangers; residual risk is wasted dial slots.

"Known" excludes peers self-registered through inbound ALPN (`MemberSource::Wire`). Trusted: known contacts, members the **app** named at subscribe (`MemberSource::App`), online gossip neighbors on that topic. An attacker passing the gate can only delay ~3 s per round (held pokes are scheduled, not dropped). `subscribed_as` is still checked on both ALPN sides.

## Failed pulls are rescheduled

Nothing else recovers a failed pull on a chain topology (push needs a new write, `catch_up_with` runs at subscribe, `NeighborUp` pulls only from direct neighbors, `spawn_gossip_health` resubscribes only). So failure starts a **retry chain**, last attempt redirected:

| Attempt | Target | Delay | Timeout |
|---|---|---|---|
| 1 | `f` | — | 15 s |
| 2 | `f` | 2 s | 5 s |
| 3 | `f` | 8 s | 5 s |
| 4 | **another peer**: `delivered_from` → `online_peers` → latest `last_seen` member | 30 s | 5 s |

- **`inflight` is the only mutual exclusion** (`seen`+`pulled_at` can be pruned mid-dial, spawning a second chain).
- **Separate `retry_slots`** (2) taken **before** `catch_up_slots` (8), so a dead writer cannot starve `catch_up_with`/`resync_topic`.
- **Backoff `sleep`s outside the permit**; jitter re-randomized each attempt.
- **Attempt counter keyed by `(topic, writer, generation)`**; when exhausted, `pending` is dropped only if still the same generation.
- **Success also returns a generation that arrived meanwhile.**
- **16-round cap per chain**, never reset: attempt 0 skips `retry_slots`, uses the full timeout, and bills no token, so without a cap an unsigned-poke attacker keeps a free chain alive. Past the cap the next poke starts a new chain and pays a token.

> **The known gate must be three separate statements, not a `||` chain:** a temporary in one `let` lives to the semicolon, holding `contacts` + `topic_members` while awaiting `online_peers`, the reverse of `resync_topic` (ABBA, permanent deadlock of the fabric).

### Dial cost ceiling

Per-node token bucket, blind to the forwarder: burst 8, refill 1 per 3 s; empty → **scheduled**, not dropped. The divisor is saturated before `as u32` (release lacks `overflow-checks`), **and** stamp `last` is clamped forward so it is never behind the full-refill time (otherwise a storm after idle passes hundreds of dials). It protects **our own dial slots**, not the victim; a forged poke costs up to 4 dials with the retry chain.

## Intended side effect

Without pokes, a topic whose payloads are always oversized has no gossip traffic, `presence_up` never fires, and targeted push loses its targets. The tiny poke restores traffic.

## Left undone

- Jitter scaling with swarm size (>~32 peers).
- `topic_members` stays in-memory, `peer → {last_seen, trusted}`, cap 64; pruning drops **untrusted, longest-unheard** first. Push targets: online neighbors fill ≤5 of 8 slots, rest from members (newest first, shuffled among top 16).
- Not epidemic: all receivers pull from `f`. For much larger swarms, pulling from `delivered_from` is the next direction but needs its own retry.

## Rejected alternatives

- **Per-forwarder quota:** penalizes honest upstream neighbors in chain/hub topologies, `Skip` revives silent dropping, it can be weaponized for censorship, and k identities bypass it.
- **Raising `GOSSIP_WIRE_LIMIT`:** `read_lp` uses the receiver's limit, so old peers disconnect.
- **Doc wire full-snapshot → delta** (`sync_generate`/`sync_receive`): fixes the root cause but is a separate project with larger interop risk.
- **Large-payload path for Ephemeral:** still rejected up front.

## Testing

`plugins/DChat/harness/dchat-transport-e2e.sh --only=sentinel` (8 peers, **chain topology**: peer i given only `members=[peer i-1]`; with all peers as members `catch_up_with` shortcuts the assertion). Measure channel state via an **ephemeral topic with a tiny payload**, not `docs/put` (it inflates its own topic past the threshold). Only `msgs_data_recv` at the **receiver** is valid evidence.
