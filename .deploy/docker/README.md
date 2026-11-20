# Docker multi-peer: several DLabsOS instances for P2P/DChat testing and deploys

This harness runs **several full DLabsOS instances** on one or many machines, each with its own
identity, DB and ports. It is for testing features that need more than one install (P2P, DChat,
cross-node DMarket), walking through install -> "Welcome" wizard -> lock screen, and real
homelab/VPS deploys.

Different purpose from `daemons/p2p/Dockerfile`, which tests NAT between two machines on different
networks with `--network host`.

## Layout

Three images in one lineage; only the last is rebuilt when code changes:

- **`Dockerfile.base`** -> `dlabsos-base:local`. OS layer: FrankenPHP + PHP extensions + supervisor.
  No repo source, so the layer does not go stale on code changes.
- **`Dockerfile.builder`** -> `dlabsos-builder:local`, `FROM` base + Go, Rust, Python, composer.
  PHP is needed because daemons build via `php artisan daemon:build`, so the manifest interpreter
  and the compilers must sit together. Deriving from base also guarantees the same glibc in compile
  and runtime stages.
- **`Dockerfile` (root)** -> `dlabsos:latest`. Three stages: `deps` on the builder, `assets` on
  `node:24` taking packages from `deps`, `runtime` back on base.
- **`supervisord.conf`**: in-container processes `octane`, `queue`, `p2plisten`, `p2pd`, `metricsd`,
  `caddy` (all on); `aichatd` is off by default.
- **`entrypoint.sh`**: Laravel setup (key:generate, migrate, ...) + daemon dirs, then starts supervisord.
- **`.env.docker`**: container `.env` template.
- **`docker-compose.yml`** (root): 4 ready peers (`peer-a`..`peer-d`).

## Usage

```bash
# 1) Base then builder (once, or when the PHP/Go/Rust version changes). Order matters:
#    builder derives from base.
make toolchain

# 2) The DLabsOS image: REPEAT ONLY THIS after code changes
docker compose build

# 3) Run
docker compose up
```

`.deploy/build-docker.sh` wraps all three (`--toolchain`) and can push the result to the registry
(`--push`).

The image **published** to the registry is not built by these steps: that is CI work
(`.gitea/workflows/build-image.yml`, runner `vps-amd64`, see
[`docs/00-reference/72-container-image.md`](../../docs/00-reference/72-container-image.md)).
The steps above build the harness on your own machine.

### Dependencies live in the cache, not the image

`RUN --mount=type=cache` keeps the cargo registry, Go module cache, pip/npm and composer caches
outside image layers, persisting across builds on the same machine. The first build on a machine
downloads everything; later ones do not unless a lockfile changes.

The cache is **local** to the building machine; the registry is why that does not matter: other
machines pull the finished image. The registry serves `linux/amd64` (built natively on the homelab,
pulled by the VPS); a Mac builds arm64 for itself, since compiling Rust under emulation costs far
more than building natively in two places.

### Which packages ship

Not decided by the Dockerfile, and not a name list. `php artisan package:prune-noncore` removes every
`plugins/*`/`widgets/*` whose manifest lacks `"protected": true`, the same marker that forbids
uninstalling built-in packages (`App\Support\ProtectedPackage`). What is removed is printed in the
build log, so a dirty source tree shows rather than hides.

It sits upstream on purpose: before `composer dump-autoload`, before `daemon:build`, and before the
`assets` stage takes `plugins/`+`widgets/` from `deps`. The biggest leak is that last stage:
`pluginLoader.js` uses `import.meta.glob('plugins/*/frontend/main.js')`, so any package present at
`npm run build` is bundled into `public/build`.

### Which daemons ship

Not decided by the Dockerfile. `php artisan daemon:build` reads the `"daemon"` block of each manifest
(the same source `drunnerd` reads in production) and puts the artifacts in `storage/daemons/{slug}`.
Daemon packages present in the repo are built; absent ones are not. Adding a package never requires
touching this file.

Accepted consequence: the build uses `cargo build --release` per the manifest (production profile,
with LTO). The first build is slow; later ones use the warm cache mount, and the binary is identical
to the one production runs.

## Why `P2P_ALLOW_ORIGIN`/`P2P_DAEMON_BASE_PUBLIC` must be set per peer

Browser JS (`resources/js/kernel/p2p/client.js`) fetches the p2pd daemon **directly** (SSE `/events`,
etc.), **not** through a Laravel proxy. Laravel ALSO calls p2pd itself (contact proxy, `P2pService`):
two callers with different network views, so `config/p2p.php` has TWO base URLs:
- `daemon_base` (env `P2P_DAEMON_BASE`, **NOT overridden** in compose): used by Laravel itself
  (`Http::` inside the container), default `http://127.0.0.1:3040` (container-internal port).
- `daemon_base_public` (env `P2P_DAEMON_BASE_PUBLIC`, MUST be overridden per peer): sent to the
  BROWSER via `/api/p2p/info`, and must be the **host-mapped** port (`http://127.0.0.1:13040`, per
  `-p 13040:3040`); plain 3040 is unreachable from a browser on the host. (If Laravel is given the
  host port it fails with `cURL error 7: Failed to connect`, since that port is only valid from outside
  the container; see `app/Services/P2pService.php::daemonBase()` vs `publicDaemonBase()`.)
- `P2P_ALLOW_ORIGIN` (p2pd CORS flag) must list the Laravel origin the browser uses
  (`http://localhost:15758`), since that is the fetch `Origin` header; the p2pd default only fits `:5758`.
- p2pd **must** bind `--addr 0.0.0.0:3040` (not `127.0.0.1`) inside the container: Docker port
  publishing (`-p`) only reaches processes listening on all container interfaces. Already so in `supervisord.conf`.

## Daemons run by supervisord

What is **built** is decided by manifests (see "Which daemons ship"). What is **started** is decided by
`supervisord.conf`, a deliberate choice: not everything built needs to run in this harness.

- **`metricsd`**: the browser-facing address comes from `METRICS_DAEMON_BASE_PUBLIC` via
  `/api/metrics/info` (`config/metrics.php`, `widgets/Metrics/frontend/metricsStore.js`), so each peer
  points at its own host-mapped port. Port `3030` must be published per peer in compose (already done
  in `docker-compose.yml`).
- **`aichatd`**: needs `CLAUDE_CODE_OAUTH_TOKEN`, read from `widgets/AiChat/daemon/ai-chat/.env`
  (`config.py`) or the process env. Set it in compose, then
  `docker exec <container> supervisorctl start aichatd`.

## Gotcha when testing daemon code changes: rebuilding the image is NOT enough

The named volume `peer-*-storage` mounts `storage/daemons/p2p` (where the **`p2pd` runtime binary**
lives, not just identity/data), so once the volume is populated it **shadows the new p2pd binary**
built into the image. A plain rebuild + `up` still runs the OLD p2pd, and daemon changes seem to have
no effect. **Run `docker compose -f docker-compose.yml down -v`** (drop volumes) before `up` every time
you test a daemon code change; identity + DB go fresh (back to the wizard), which is the price of a full reset.

`.dockerignore` **must exclude `.dlabs/php-source-loader`**: the multi-GB artifacts there bloat the
build context (2.4 GB+). Keep it excluded when adding ignore patterns.

## Multi-peer test-bed on VPS/homelab (Linux host required)

The harness is also the **multi-peer P2P** test-bed (4 peers) for DChat across several DLabsOS peers:
cross-peer blob pull, contact/nickname sync, 1:1 messages and encrypted groups. Run it through a docker
context to a **Linux** machine (VPS or homelab, e.g. `docker context use kemenpora-dev` / `homelab`),
**not** Docker Desktop macOS: there, multi-container P2P fails to connect (NAT hairpin between containers
on one Docker host), while on a Linux host containers on one bridge dial each other via mDNS without an
external presence server. Details in
[`docs/00-reference/70-docker-test-harness.md`](../../docs/00-reference/70-docker-test-harness.md).

Daemon code changes in this harness are subject to the volume gotcha above (`down -v` required).

### Cheap alternative: several `p2pd` on one Mac (no containers)

Running 2-3 `p2pd` directly (separate identity/config/DB, no Docker) on one machine is still the cheapest
way to prove real P2P flows that do not need a real network topology. Limits that always apply:

- **Document sync (MergeDoc, `/docs/put` -> `/docs/entries`) crosses reliably between local daemons**,
  identical to VPS container tests, so if a doc does not arrive locally, suspect a harness/script bug first
  (two real cases: truncation of URLs with colons, and an assertion that passed a nonexistent key), not an
  environment limit.
- **Gossip feeds cannot be relied on to connect here**: `POST /mailbox/send` arrives reliably, but the
  gossip topic often never connects (`GET /presence/online` stays empty, the receiver's `feed/inventory`
  is empty even after both sides `feed/subscribe`). Design feed tests through the ingest pipeline directly;
  keep mailbox/doc for what truly needs cross-node testing here. `online_peers` derives from gossip topic
  membership, so it **must not** be a precondition for sending anything.
- **mDNS makes ALL local daemons know each other**, including the production daemon `:3040`, and marks it
  `trusted` (LAN meeting). An "A does not know C" topology **cannot** be enforced on one machine this way;
  if needed, turn off the node that must not answer, do not rely on the contact list.
- **The key vault is shared by all nodes and writes to production `storage/licensing/keys/`.** Tests needing
  a passphrase create a real Argon2id envelope in that production location. Check whether the envelope
  exists first (never overwrite) and delete it after the test.

## Accepted limits

- **Not a real NAT/relay test**: two containers on one Docker host share a local network address, like the
  note in `daemons/p2p/Dockerfile`. Local mDNS (Docker bridge) is PROVEN to work between containers (faster
  than the public relay), but it is still not a real NAT hole-punch measurement.
- PHP image = 8.4 (composer needs `^8.3`), not production's 8.5, so it is not full production parity.
