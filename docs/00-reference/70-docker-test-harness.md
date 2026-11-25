# Docker Test Harness (multi-peer)

Four-peer harness (`peer-a`…`peer-d`) for features needing several installs (P2P/DChat, cross-node DMarket, DWallet replication). Image build: [`72-container-image.md`](72-container-image.md).

- Compose: `docker-compose.yml` at repo root (HTTPS: `docker-compose.https.yml`). Image tooling: `.deploy/docker/` + root `Dockerfile.server` (and legacy `Dockerfile`).
- A Mac build is arm64 for that machine only, never pushed.
- Multi-daemon P2P tests must run in their own isolated network, or auto-discovery finds test nodes on the LAN and pollutes the production contact directory.

> [!NOTE]
> **Phase 6 Native Container Update:** The four-peer harness (`peer-a`…`peer-d`) defaults to the native `dlabsos-server:latest` image built from `Dockerfile.server` (`apps/server`, Alpine 3.20, non-root user `dlabs:1000`). It boots standalone via Axum and native Rust kernel services without requiring PHP, Node, or Go daemon stacks. The legacy multi-runtime image remains accessible until Phase 7 final cutover.

## Daemons run under Supervisor here

No launchd and no `drunnerd` in the image, so Supervisor runs the daemons (reverse of the macOS host); `daemon:sync` is meaningless in a container. `NodeCapabilities` reports `daemon_runner: false`, and DChat package delivery **refuses** packages with daemons on such nodes (they'd install but never start).

## Storage volume masks daemon binaries

Supervisor runs `/app/storage/daemons/p2p/p2pd`, but named volume `peer-*-storage` is mounted at `/app/storage` and is populated from the image only while empty. After changing daemon code, `compose build` + `up --force-recreate` still runs the **old** binary; new routes answer 404/405, which reads like a routing bug.

**Rule:** after any daemon code change (`daemons/*/` or `{package}/daemon/{slug}/`), run `docker compose down -v` before `up`, and verify via new behavior with `curl`, not "build succeeded". Laravel and frontend enter via image layers, so a session can half-pass (web new, daemon old).

## Machine-id lives on the volume

KeyVault hot keys (root shares, operational-signer, buyer) are wrapped machine-bound to `/etc/machine-id`. If it changes the keys **cannot be unlocked** (error reads like a wrong passphrase), RootPolicy and certs stay but private keys are dead, and the "root already bootstrapped" guard blocks re-bootstrap.

The value is kept at `/app/storage/machine-id` (named volume) and `entrypoint.sh` copies it to `/etc/machine-id` each boot (`/etc` is in the writable layer, so every recreate would otherwise mint a new one).

- `DLABSOS_MACHINE_ID` overrides both.
- A container that predates this storage **adopts** its current `/etc/machine-id` (minting a new one would kill the keys to save).
- `down -v` discards it with the volume: new node, new P2P identity, old keys irrelevant.

## Octane server is derived from the OS, never set in `.env`

`config/octane.php` picks `frankenphp` on POSIX and `roadrunner` on Windows (no FrankenPHP build there). No `OCTANE_SERVER` is read; never add one.

`octane:reload` picks its inspector from `config('octane.server')`, **not** from supervisord's `--server=`. If they diverge, reload fails with `Undefined array key "rpcPort"`, workers don't reload, the old Vite manifest is served, and the page goes **white** (its bundle was deleted). Package install ends in `RebuildAssetsJob` → `octane:reload`, so this shows up as an unopenable desktop until Octane is restarted by hand.

Check: `curl -s http://…:15758/ | grep -o 'assets/main-[A-Za-z0-9_-]*\.js'` must name a file in `public/build/assets/` inside the container.

## `network_mode: host` is not used

On Docker Desktop macOS it makes the container **unreachable** from the browser (`localhost:15758`/`15759` refused): containers live in a VM namespace, and ports aren't forwarded without the beta "Enable host networking" setting plus a restart. Native Linux is transparent. Compose keeps `sysctls: net.ipv6.conf.all.disable_ipv6=1`, which fixes `pkarr_publish Network is unreachable` (a separate problem, often confused with NAT hairpin).

## Limit: two containers on one host are not a NAT test

Containers on one bridge sit behind the same NAT, so iroh discovery/hole-punch fails (`IPv4 address detected by QAD varies by destination`, relay `Ping timeout`).

- OK for one-sided tests (layout, UI, per-node flows). Not valid for two-way mesh connectivity on Docker Desktop macOS.
- Multi-container P2P works on a Linux Docker host (VPS; contexts `kemenpora-dev` / `homelab`), where the harness is valid end to end.

## Access from another machine's browser

When the harness runs on homelab/VPS, set `PUBLIC_HOST` **before** `up`:

```bash
PUBLIC_HOST=192.168.112.105 docker --context homelab compose up -d
```

Otherwise the daemon is unreachable from the browser, `myId` is `null`, and DChat silently no-ops (metrics/SSE too). Symptoms: [`50-workspace/70-p2p/60-trust-resilience.md`](50-workspace/70-p2p/60-trust-resilience.md).
