# Research: rewriting the P2P kernel with go-iroh

Snapshot 2026-11-17. Question: can `daemons/p2p` (p2pd, Rust) migrate incrementally to Go without breaking running nodes? Motivation: p2pd builds are heavy on low-spec developer laptops. Conclusion: feasible but deferred; do not migrate now.

Spike code and raw evidence: `.dlabs/go-iroh-spike/` (machine-local, untracked): `irohspike` binary (~1k lines of Go mimicking p2pd's HTTP routes and wire protocol), per-gate scenario scripts, JSON results in `results/`.

## Tested

| Component | Version |
|---|---|
| p2pd | iroh 1.0.3, iroh-gossip 0.101.0, automerge 0.5, rustc 1.100.0 |
| Go port | `github.com/tmc/go-iroh` v0.3.0 (pure Go, no cgo, not an n0 project) |
| Go CRDT | `github.com/MichaelMure/gotomerge` v0.1.0 |
| FFI binding | `git.coopcloud.tech/decentral1se/iroh-go` (checked, unused) |

Topology: kemenpora-dev (open public host), dietnyaman (public host with stateful ufw: unsolicited inbound UDP dropped, so direct paths need hole punching), homelab (behind home NAT with port translation; node in an isolated Docker bridge so mDNS does not touch the production LAN).

## Results per gate

| Gate | Result | Evidence |
|---|---|---|
| G0 build | Pass | build table below |
| G0 identity | Pass | same `identity.key` gives identical EndpointId in Go and Rust |
| G1 ALPN handshake | Pass | `dlabsos/p2p/0` ping 8/8 across Go<->Rust, Rust<->Rust, Go<->Go between VPSs |
| G2 traversal | **Partial** | between VPSs on par with baseline; with home NAT, Go calling Rust behind NAT never goes direct |
| G3 gossip | Pass | iroh-gossip 0.101 both ways, 3500 B payload, burst of 1000 messages 1000/1000 without duplicates |
| G4 mailbox | One-way | Go->Rust passes (small and 160 KB); Rust->Go blocked by contact-sync (automerge) |
| G5 automerge | **Fail** | gotomerge reads Rust snapshots, but its writes are rejected by Rust automerge |
| G6 self-hosted relay | Pass | Go `iroh-relay` serves Rust 1.0.3 and Go nodes, both-way relay path |
| G7 soak | **Partial** | 110 min memory-stable; Go->Rust lost direct path from minute 1; one `authentication failed` drop at minute 22 |

### G0: build cost

Measured in a `--cpus 2 --memory 4g` container on the same VPS as a weak-laptop proxy.

| Build | Time | Peak RAM | Cache |
|---|---|---|---|
| p2pd `cargo build --release` cold (full LTO, `opt-level=z`) | 5 m 03 s | 1.6 GB | `target/` 725 MB |
| p2pd fast profile cold (no LTO, `codegen-units=16`, `opt-level=1`) | 3 m 26 s | 1.1 GB | - |
| p2pd fast profile, incremental | 35 s | 1.1 GB | - |
| `irohspike` Go cold (incl. module download) | 58 s | 305 MB | 234 MB |
| `irohspike` Go incremental | ~1 s | - | - |

`irohspike` is ~1k lines vs p2pd ~15k, so Go numbers understate a full port; the gap is still dominated by dependencies (429 crates in p2pd). `CGO_ENABLED=0` cross-compile to darwin/arm64, linux/amd64, linux/arm64, windows/amd64 works with no extra toolchain; binaries 10-12 MB.

### G2: direct path

Each trial restarts both nodes (no cached path). Direct = `path` is `direct` or `mixed` in the `/connect` response.

| Category | Between VPSs (n=20) | With home NAT (n=24) |
|---|---|---|
| Rust->Rust (baseline) | 19 | 18 |
| Rust->Go | 17 | 23 |
| Go->Go | 20 | 17 |
| Go->Rust | 19 | **12** |

- Go on a public host calling **Rust behind NAT**: 0/12 direct (Rust->Rust baseline same position 12/12); the connection still works via relay.
- Rust behind a stateful firewall calling Go on an open host: 7/10 direct, median 10.7 s to direct (baseline 9/10).
- Other directions equal or better than baseline.

go-iroh's caller-side hole-punch coordination (QNT) is not on par with Rust iroh; go-iroh's own interop matrix excludes NAT traversal.

### G3, G4, G6

- Gossip: mesh rust-k <-> go-k <-> rust-d interops (HyParView ForwardJoin via Go; ~1000 messages forwarded).
- Mailbox crypto ports exactly (raw X25519, ChaCha20-Poly1305 12-byte nonce/empty AAD, ed25519 over `signing_bytes`); Rust->Go fails because p2pd learns `enc_pubkey` only via automerge contact-sync.
- Self-hosted Go `iroh-relay` (port 47340, `relay_url` in `config.json`) serves both node types.

### G5: automerge

- gotomerge reads automerge 0.5 snapshots from Rust (`from_rust` value readable).
- gotomerge `Merge()` discards the content of documents loaded from a snapshot (repro in `results/gotomerge-repro/`).
- Snapshots written by gotomerge are rejected by Rust automerge: `invalid changes: a change referenced an actor index we couldn't find`, via both gossip and merge-sync (`results/g5-rust-reject.log`).
- gotomerge has no sync protocol, which contact-sync needs.
- Official `automerge-go` uses cgo to the Rust library, so it does not remove the Rust toolchain need.

So the `doc`, `contacts`, and merge-sync pipes have no Go path that interops with Rust nodes.

### G7: soak

Go at kemenpora <-> Rust at dietnyaman, 110 minutes, 135 samples (two-way ping each; every second sample also one gossip message per direction).

- Ping: Go->Rust 134/135, Rust->Go 135/135.
- Flat memory: Go 8.2 -> ~10 MB, Rust 5.4 -> 9.5 MB; no leak.
- **Direct path does not hold from the Go side:** Rust->Go direct 135/135, but Go->Rust on the same pair fell to relay from minute 1 and never returned (131 relay, 3 direct), consistent with G2.
- **One drop at minute 22:** p2pd logged `accepting failed: ... authentication failed` for the inbound connection; the same second Go->Rust ping failed and the gossip neighbor dropped. Cause not dissected; candidates: session resumption/0-RTT or QUIC key update between the quic-go fork and noq.
- Gossip only 13/67 per direction, all before the drop, because `irohspike` has no rejoin loop (p2pd does, but only toward its contacts, and the Go node was not a contact). The message loss is a test artifact; the connection drop is not.

## Pitfalls found

- **go-iroh does not publish its own endpoint address.** Rust does it automatically. In Go the app must watch `Endpoint.WatchAddr()` and call `AddressLookupServices.Publish`; otherwise Go nodes cannot be found by id.
- **go-iroh's default relay is the n0 canary** (`*.relay.n0.iroh-canary.iroh.link`), unlike production iroh 1.0.3 (`*.relay.n0.iroh.link`). Interop works, but production should set an explicit `relay_url`.
- **DNS resolvers cache NXDOMAIN for pkarr records up to ~14 days.** `dns.iroh.link` SOA TTL is 1,209,600 s and the Vultr resolver (108.61.10.10) honors it; an id looked up before publishing is "missing" that long there, while 1.1.1.1 still returns it. Applies to Rust and Go nodes; in Go, add `N0PkarrResolver` (HTTP) as a second resolver.
- **Remote tests over SSH need multiplexing:** one SSH connection per `curl`/`docker` hits the target sshd `MaxStartups`.

## Decision

The P2P kernel is feasible to move to Go but **deferred**. Goal: one language across DLabsOS daemons and no Rust toolchain for developers. Work is tracked in `.dlabs/handovers/pending-work.yml` (cluster `p2pd_ke_go`); when it starts, record the decision in the P2P docs under `docs/00-reference/50-workspace/70-p2p/`.

## Recommendation

**Not now.** Transport (handshake, gossip, one-way mailbox, relay) interops with running 1.0.3 nodes, but two blockers prevent an incremental migration without breaking the mesh:

1. **Automerge (G5).** The `doc`, `contacts`, and merge-sync pipes cannot be ported without one of: an interoperable Go automerge (does not exist); a new wire format for those pipes (breaks old nodes on them); or keeping Rust for that part.
2. **Direct path from Go (G2, G7).** Go calling Rust behind NAT never goes direct, and on long-lived connections Go->Rust loses direct within a minute; traffic falls to relay, degrading calls and large transfers. The G7 `authentication failed` drop is also unexplained.

For the original problem (heavy builds), the low-risk path is **distributing prebuilt `p2pd` binaries from CI** and using the fast build profile for those who change p2pd.

## Migration path

`doc`/`contacts` hold flat last-write-wins maps, so: (1) add an LWW map format on a new p2pd ALPN while still serving automerge, release, wait for all nodes; (2) fix or report the two go-iroh issues; (3) port to Go (~15k lines) speaking only LWW + proven transport, with Rust and Go nodes coexisting; (4) drop automerge. Steps 1-2 are safe regardless of outcome.

Revisit when: gotomerge (or another implementation) passes write/merge tests against Rust automerge and has a sync protocol; go-iroh fixes caller-side hole punching (report the G2 findings upstream); or the `doc`/`contacts` pipe format is consciously replaced. Rerun `.dlabs/go-iroh-spike/scenarios/` then.
