# Container Image

Building, pruning, and publishing the container image, and what it holds at runtime. Harness usage: [`70-docker-test-harness.md`](70-docker-test-harness.md); non-container installs: [`75-native-release.md`](75-native-release.md).

> [!NOTE]
> **Phase 6 Native Server Container:** The native image `dlabsos-server:latest` is built from `Dockerfile.server` (multi-stage Alpine image with non-root user `dlabs:1000`, containing `apps/server`). It eliminates PHP, Node.js, and Python runtimes from the container distribution. The pipeline (`.gitea/workflows/build-image.yml` and `.deploy/build-docker.sh`) builds both native and legacy images until Phase 7 cutover.

## Build rules

| Rule | Mechanism | Why |
|---|---|---|
| Daemon list comes from manifests | `php artisan daemon:build` reads each manifest's `"daemon"` block; the Dockerfile never names daemons | no drift when daemons move to packages |
| Non-core packages pruned upstream | `php artisan package:prune-noncore` removes anything without `"protected": true` before classmap, daemons, assets | local non-built-in packages must not land in the public image |
| Built by a self-hosted CI runner | `.gitea/workflows/build-image.yml` | BuildKit cache + native amd64/arm64 without QEMU |
| No tests in the pipeline | `tests/` in `.dockerignore`; composer `--no-dev --no-scripts`; `tests/Feature/BuildExcludesTestsTest.php` rejects test commands in `Dockerfile`, `.deploy/`, `.gitea/workflows/` | tests already ran on the workstation. The "no non-core package slipped through" step checks the built artifact's composition and is allowed |
| Toolchain ships in the image | `node` + `npm` (from `node:24-bookworm-slim` via a borrowed stage; `COPY --from` takes no variables), `composer`, `git` in `dlabsos-base` | packages ship as **source** and compile on the target node, so chunk hashes match the host kernel |

## Stages

Base → builder → result. Stages of the result image:

| Stage | Content |
|---|---|
| `source` | `composer install --no-dev`, source tree, `package:prune-noncore` |
| `deps` | `dump-autoload` + `daemon:build` (cargo/go/venv), `FROM source` |
| `assets` | `npm ci` + `vite build`, copies `plugins/`+`widgets/` from **`source`** |
| `runtime` | tree from `deps` + `public/build` and `node_modules` from `assets` |

`assets` hangs on `source` so Vite runs in parallel with `cargo build --release`. `runtime` copies the tree from `deps` only (a second path would let pruned packages back in).

## Frontend toolchain in the runtime

A node receiving a package runs `PluginLifecycle::steps()` itself and recompiles it (alias `@dlabsos/*` in `vite.config.js`); without the toolchain a windowed plugin lands but is never bundled.

- `node_modules` is copied from stage `assets` (no `npm ci` at install): installs can't depend on the npm registry, and versions must match the image's `public/build`. It includes `node_modules/.cache/laravel-vite-plugin/fonts` (`bunny()` otherwise reaches `fonts.bunny.net`); `docker run --rm --network none … npm run build` passes.
- `node_modules` and the Python venv are excluded from the runtime `chown` (tens of thousands of files; supervisord runs as `root`).
- Image is ~2.6 GB (~2.0 GB without toolchain), accepted to keep **one install path** (`PluginPackager::import()` → `PluginLifecycle`).

## Build context

`.dockerignore` **must** exclude all of `.dlabs/`: multi-GB test artifacts in `php-source-loader/` (context grows 3 GB+, remote transfer takes tens of minutes) plus credentials and client case data that must never enter an image.

## Publishing

`.gitea/workflows/build-image.yml` runs `.deploy/build-docker.sh` on `act_runner` labeled `vps-amd64`, pushing `git.dlabs.id/dlabs-os/core:latest` and `:{short-sha}`. Never built from a laptop.

- `dlabsos-base:local` / `dlabsos-builder:local` build only if absent; they change only on PHP/Go/Rust version bumps (`workflow_dispatch` input `toolchain`, default `false`, or `--toolchain`).
- Runner is **host mode**: `docker build` uses the VPS's daemon and BuildKit cache (second build minutes vs hours; `docker` mode discards the cache).
- 2 vCPU suffices: a cold build (all daemons incl. `cargo build --release` with LTO) takes 10 minutes. Gitea job timeout defaults to 3 h; runner `timeout` is 6 h.
- After the push the job deletes local `core:{short-sha}` tags except the two newest (and `latest`); the registry is the copy of record. It then prunes build cache unused for 24 h (`docker builder prune --all --filter until=24h`), so only layers of superseded builds go; `:local` base/builder/bundler images stay.
- Push needs org secret **`REGISTRY_TOKEN`** (scope `write:package`): Gitea 1.23's per-run token is rejected by its own registry (`docker login` → `unauthorized`). Without it only the last step goes red.
- From a dev machine, `docker --context homelab` builds much faster than local.
