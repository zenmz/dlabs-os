# Native Release: core bundle artifacts

Assembling, publishing, verifying, and installing the self-contained bundle for machines without containers. Container path: [`72-container-image.md`](72-container-image.md).

> [!NOTE]
> **Phase 6 Native Release Pipeline:** The native release pipeline (`.gitea/workflows/build-bundle.yml` and `cargo xtask release` / `cargo xtask update-manifest`) replaces legacy `core:bundle` with:
> - Tauri 2 desktop installers: `.dmg` on macOS, `.AppImage`/`.deb` on Linux, NSIS `.exe`/`.msi` on Windows.
> - Headless server cross-target binaries: `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, and `x86_64-pc-windows-gnu` packages (`dlabs-server`).
> - Signed update manifests: `latest.json`, `stable.json`, and `beta.json` generated per release channel.

A release is a standalone bundle per OS/arch (`core:bundle`) carrying runtime, daemons, engine, and compiled dependencies: install configures, never compiles. One artifact serves one OS+arch. The image **deletes** non-built-in packages; the bundle **copies** built-ins (deleting in a dev working tree would remove packages no core repo tracks; see [`10-structure.md`](10-structure.md#repositories-and-untracked-data)).

## Assembling

```bash
make bundle                                  # this machine (macOS: darwin-arm64)
make bundle-matriks                          # linux-amd64 + linux-arm64 + windows-amd64, in the bundler image
php artisan core:bundle --target=linux-arm64 --target=windows-amd64
php artisan core:bundle --tanpa-daemon --tanpa-arsip   # inspect the tree, fast
php artisan core:bundle --cache-daemon=/cache-target    # persistent Rust target/
```

- `--target` repeats; targets assemble **sequentially** (shared cargo registry and download cache).
- HOST picks build-command syntax; TARGET picks tokens, env, engine, archive shape (`App\Support\Daemon\BuildTarget`; tokens in [`35-process-runner.md`](35-process-runner.md#field-contract)).
- A `--staging` inside `base_path()` (even via `..`) is rejected.
- `--cache-daemon=DIR` stores `daemons/p2p/target` keyed by target + rustc version + `Cargo.lock` hash; mismatch = cold start. `--tanpa-cache-daemon` disables. It only hits because `CoreBundle` preserves mtime when copying (cargo rebuilds by mtime). The CI cargo-registry cache covers downloads only. Measured darwin-arm64: cold 5m55s, warm 42s–1m18s.

## Publishing

A push of tag `v*` assembles the official artifacts (separate from CI builds on `main`).

| Target | Assembled by |
|---|---|
| `linux-amd64` | CI runner `vps-amd64`, native |
| `linux-arm64` | same runner, cross (`gcc-aarch64-linux-gnu` + rustup target) |
| `windows-amd64` | same runner, cross (mingw-w64 + downloaded Windows PHP/rr/node) |
| `darwin-arm64` | **manual** on a Mac (`make bundle`), attached to the same release; macOS has no legitimate cross-compile path |

- The three CI targets run in **one step, sequentially** (`.gitea/workflows/build-bundle.yml`); each artifact is checked by `.deploy/periksa-artefak.sh` before attaching to the release. The checker lives in the repo so it can run by hand on local artifacts.
- Bundler image: `docker build -t dlabsos-bundler:local -f .deploy/docker/Dockerfile.bundler .deploy/docker`.
- **Format is gzip, not zstd:** on fresh Debian 11, Ubuntu 20.04/24.04, Rocky 9, Alpine, `tar`+`gzip` exist and `zstd`/`xz` do not; a zstd artifact would require internet to install a tool.

### Compatibility floor

Linux artifacts are built on **Debian bullseye** (glibc 2.31) in the bundler image: works on Debian 11+, Ubuntu 20.04+, RHEL/Rocky 8+; not on Alpine/musl or 32-bit. The floor is set by the BUILD machine; a binary built on newer glibc fails with `GLIBC_2.xx not found`. FrankenPHP is static and unaffected; `p2pd` (Rust) and `runtime/node` bind it.

## Artifact contents

| Part | Notes |
|---|---|
| Core tree | `app/`, `config/`, `resources/`, `routes/`, `daemons/`, plus `plugins/`+`widgets/` with `"protected": true` |
| `vendor/` | `composer install --no-dev --optimize-autoloader` in staging |
| `node_modules/` | the **exact** version that built `public/build`; shipped packages run `npm run build` on the target, so Node, npm, Composer ship too |
| `public/build/` | `npm run build` output |
| `storage/daemons/{slug}/` | already-compiled daemon binaries |
| `frankenphp` | at the root (Octane looks there) |
| `runtime/` | `node` + `npm-cli/`, `composer.phar`, `php`/`composer`/`npm`/`npx` shims, `periksa-keutuhan.php`, `pywheels/` |
| `storage/daemons/drunner/units.d/` | Laravel sidecar units + eligible repo dropins |
| `MANIFEST.json` | os, arch, version, commit, daemon list, sha256 of engine & binaries |
| `install.sh` / `install.ps1`, `README.md` | installers; install steps + limits |

Never included: `tests/`, `.git`, `.env`, `database/database.sqlite`, assembler's `storage/`, `target/`, `.venv`, nested `node_modules`, symlinks (`public/storage` is recreated by `storage:link`).

## Engine and runtime

`frankenphp` is the HTTP server **and** PHP CLI (`./frankenphp php-cli artisan …`): no system PHP needed.

- Installing a shipped package runs `PluginLifecycle::steps()` on the target. It calls `composer`/`npm`/`php` bare via PATH, so `runtime/` holds shims (written relative to themselves, no absolute paths) and `PluginLifecycle::buildPath()` puts that dir first.
- It works from existing `vendor/` and `node_modules/`, so no network; `npm run build` passes offline thanks to `node_modules/.cache/laravel-vite-plugin/fonts` (`bunny()` otherwise reaches `fonts.bunny.net`).
- Under `frankenphp php-cli`, `PHP_BINARY` is **empty**; Composer derives `@php` from it and builds a malformed script command. The composer step therefore uses `--no-scripts` and `package:discover` runs separately. A `php` shim does not help.

### Cross-arch

Native targets use the assembler's binaries; cross-arch targets cannot:

| Part | Cross-arch |
|---|---|
| engine | downloaded `frankenphp-linux-{x86_64\|aarch64}`; Windows: official Windows PHP + `rr.exe` |
| `node` + `npm` | downloaded per target from nodejs.org |
| `composer.phar` | host (platform-neutral) |
| Go daemons | `go build` with `GOOS`/`GOARCH` env, same command |
| Rust daemons | `CARGO_BUILD_TARGET` + cross linker, copy via `{CARGO_OUT}` |
| `node_modules` | two phases |

Downloads are cached (`--cache`) and checked against `Content-Length`; a size mismatch re-downloads (a truncated download otherwise SIGSEGVs on the user's machine).

**`node_modules` two phases, order binding:** the tree holds per-OS/arch native packages (`@rolldown/binding-*`, `@tailwindcss/oxide-*`, `lightningcss-*`). `npm ci` host → `npm run build` → swap to `npm ci --os=… --cpu=…` target. The `fonts` cache above is salvaged across the swap.

### Windows

Zip is assembled from Linux (Go `GOOS=windows`, Rust `x86_64-pc-windows-gnu` via mingw-w64).

- Prebuilt downloads: PHP for Windows (the **whole** folder; php.exe alone lacks its DLLs and `ext/`), `node.exe`, `rr.exe`. Cross-compiled: `drunnerd.exe`, `metricsd.exe`, `p2pd.exe`. Octane server per OS: [`70-docker-test-harness.md`](70-docker-test-harness.md#octane-server-is-derived-from-the-os-never-set-in-env). Shims are `.cmd` with `%~dp0`.
- `p2pd` cross-compiles because it uses `ring` (not `aws-lc-sys`) and `reqwest` with `rustls-tls`, so no OpenSSL/`bindgen`/`cmake`; Go daemons are cgo-free (`modernc.org/sqlite`).
- **Completeness gates publishing:** if any binary (or `npm ci --os=win32 --cpu=x64`) fails, no Windows artifact is published.
- Runtime proof is deferred to a real Windows machine; the artifact is marked NOT TESTED. Wine is not a gate.

## Desktop app (Tauri) resources

The installers built by `.github/workflows/release.yml` (macOS `.dmg`/`.app`, Linux `.deb`/`.AppImage`, Windows NSIS) carry no checkout. Before `tauri-action`, `cargo xtask desktop-bundle` writes `apps/desktop/resources/bundle/` (gitignored): `vite build` output as `public/build`, `public/` favicon and robots, `resources/themes`, and every `"protected": true` plugin/widget in `.dlpkg` layout with a fresh `wasm32-wasip2` backend. `tauri.conf.json` ships `resources/**/*`; the app adopts `{resource_dir}/resources/bundle` as its read-only workspace and installs packages into `{data_dir}/workspace` ([`30-runtime-paths.md`](30-runtime-paths.md#package-roots-bundle-and-installs)).

- Windows replaces the Laravel `launcher/windows`: the NSIS installer (per user, no admin) adds a Start Menu shortcut and, from its finish page, a Desktop shortcut to `dlabs-os.exe`, which has its own taskbar identity; a second launch focuses the running window (single instance); closing the window hides it to the tray and **Quit** in the tray stops the embedded core.
- `memory_max` is enforced on Windows from the process private commit charge (`GetProcessMemoryInfo`).

## Zero configuration

Install asks nothing. `php artisan env:init` fills `.env` (called by both installers):

| Key | Source |
|---|---|
| `APP_KEY` | `key:generate` |
| `REVERB_APP_ID/KEY/SECRET`, `AICHAT_MCP_TOKEN` | random per install |
| `APP_URL` | derived from the install port |
| P2P relay · presence · nickname | `Setting` in DB via UI (`P2pService`), not `.env` |

`env:init` is **idempotent**: configured values are never overwritten (a re-run must not mint new Reverb credentials or APP_KEY, which would make every KeyVault envelope unopenable). A key counts as unconfigured if empty or equal to its `.env.example` value. Real credentials are blanked in the shipped `.env.example` (`UNSPLASH_ACCESS_KEY`). Zero-config holds on the default port: `p2pd` allows `localhost:5758`, `127.0.0.1:5758`, `server.test:5758`; other ports need `--allow-origin`.

Broadcast config reaches the browser via `window.__DLABS_BOOT__` (`DesktopController`), not `import.meta.env.VITE_REVERB_*`: VITE values are baked at build, on a different machine than the install, so sync would silently fail. Only the app key crosses. Without a key the payload is `null` and `echo.js` does not instantiate Echo (Pusher would throw and blank the desktop). See [`50-workspace/00-desktop-kernel.md`](50-workspace/00-desktop-kernel.md).

## One OS-level service

A bundle install registers **one** thing with the OS, `drunnerd`:

```bash
php artisan runner:install              # launchd | systemd user | Task Scheduler
php artisan runner:install --dry-run    # print descriptor only
php artisan runner:install --uninstall
```

Paths derive from `base_path()`. It does **not** use `App\Support\Daemon\ServiceManager`:

1. **Namespace:** `ServiceManager`s derive `installedSlugs()` from descriptor prefix and `DaemonManager::sync()` releases slugs absent from `discover()`; the runner is never in `discover()` (no `"daemon"` block, so it doesn't supervise itself), so `sync()` would remove it.
2. **Restart semantics:** daemon descriptors use `KeepAlive {SuccessfulExit: false}`; the runner needs plain `KeepAlive` (`Restart=always`) so an exit 0 is still revived.

Octane, queue worker, `p2p:listen`, Reverb run as dropins in `storage/daemons/drunner/units.d/`, **generated by `core:bundle` into the artifact**, never committed (a committed dropin would start a second Octane on port 5758 on a dev machine).

### Repo dropins: selection per dropin

`daemons/drunner/units.d/*.json` are repo-owned; two filters decide what ships:

| Filter | Meaning |
|---|---|
| `"bundle": false` | mechanism absent in artifact installs (e.g. `core-self-update` works via git; artifacts carry no `.git`, see [`80-updates.md`](80-updates.md)) |
| artisan command must exist in `artisan list --raw` of staging | drops units of non-built-in packages (`dmigrasi-vpn-jaga` would fail every minute) |

Survivors get PHP argv rewritten to `{ROOT}/frankenphp php-cli` (or `{ROOT}/runtime/php.exe`); `unit.RuntimePath` is a fixed Homebrew-style PATH, so bare `php` never spawns.

### Python daemons: wheels ship, venv does not

A venv holds absolute paths (`pyvenv.cfg`, shebangs) and cannot be relocated; `core:bundle` skips it (`daemon:build --lewati-runtime=python`), and the bullseye bundler's Python 3.9 is too old for `claude-agent-sdk`. **Wheels** ship in `runtime/pywheels/` (target platform tag; Python 3.11/3.12/3.13). `DaemonManager` injects `PIP_NO_INDEX` + `PIP_FIND_LINKS` for `runtime: python` builds, so `daemon:sync` installs offline.

- python3 is **still required** on the user's machine; other interpreters **fail** with pip's "No matching distribution found" instead of falling back to the network. Whoever needs network runs `pip install` in that venv.
- Removing the requirement would need a single-binary daemon per target; not done. `ai-chat` is therefore dead in a bundle install.

## Integrity and provenance

| | Proves | Run | Needs |
|---|---|---|---|
| `runtime/periksa-keutuhan.php` | engine & daemon binaries match sha256 in `MANIFEST.json` (not the whole tree) | installers, before anything is touched | nothing (artifact carries PHP) |
| `core:bundle-inspect <artifact>` | required files, binary magic bytes (PE/ELF/Mach-O), script syntax, no build leftovers | before signing / CI gate | dev machine artisan |
| `core:bundle-verify <artifact>` | artifact came from the release-signer cert holder | by hand | machine holding RootPolicy |

```bash
php artisan core:bundle-inspect storage/app/bundles/dlabsos-core-v1-windows-amd64.zip
php artisan core:bundle-sign storage/app/bundles/dlabsos-core-v1-linux-amd64.tar.gz --cert-id=…
php artisan core:bundle-verify storage/app/bundles/dlabsos-core-v1-linux-amd64.tar.gz
```

Artifacts are signed with a **detached signature** (`core:bundle-sign` → `<artifact>.sig.json`). Signing is not a `core:bundle` step: unlocking needs a human's passphrase, so CI assembles unsigned and a human signs on the vault machine; the private key never reaches the CI runner. The first install on an empty machine cannot verify provenance (no RootPolicy yet); it only checks integrity.

## Verified

`linux-arm64` installed with `--network none` and no php/node/npm/composer/go/cargo: Debian 11 (32 s), Ubuntu 20.04 (31 s), Ubuntu 24.04 (31 s), Rocky 9 (31 s) all `/up` OK; six units (`app-http`, `app-queue`, `app-p2p-listen`, `app-reverb`, `p2p`, `metrics`) ran under one `drunnerd` on Debian 11, `p2pd /healthz` green. Alpine **failed at the first line** (`install.sh` needs bash), so the musl limit was never actually tested; static FrankenPHP itself runs on Alpine.

## Limits

- A second install on one machine needs its own ports/names: `p2pd` 3040, `metricsd` 3030, Reverb, runner 3034 are fixed. `install.sh` accepts `DLABSOS_RUNNER_LABEL` and `DLABSOS_RUNNER_ADDR` (also writes `DRUNNER_URL` to `.env`); other ports via `.env`.
- Without a service manager (e.g. Linux containers) install succeeds but the runner is not registered: `runner:install` writes the descriptor and prints the manual command.
- No incremental update: each artifact is full; git-based node updates do not apply ([`80-updates.md`](80-updates.md)).
