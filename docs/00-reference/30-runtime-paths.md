# Runtime Paths

Files and artifacts the app reads/writes, per-daemon layout, launchd locations, `claude` CLI credential rules. Check first when debugging ("nginx didn't reload", "aichatd Not logged in").

- App server: **Octane on FrankenPHP**, port 5758, under launchd (never `php artisan serve` on POSIX). Server per OS is set in `config/octane.php` (`frankenphp` POSIX, `roadrunner` Windows); never set `OCTANE_SERVER` ([`70-docker-test-harness.md`](70-docker-test-harness.md#octane-server-is-derived-from-the-os-never-set-in-env)).
- Package daemons live in `{package}/daemon/{slug}` + `storage/daemons/{slug}`; core daemons (p2pd, dmigrasid, drunnerd) in `daemons/{slug}`. All run under `drunnerd`, not Supervisor or per-daemon plists.
- Drivers: `SESSION_DRIVER=file`, `CACHE_STORE=file`, `QUEUE_CONNECTION=database` ([`00-architecture.md`](00-architecture.md#control-plane-does-not-depend-on-what-it-manages)). Hardcoded paths assume Homebrew Apple Silicon (`/opt/homebrew/`); Intel is not adapted.
- **On Windows none of these paths apply**: no launchd, no Unix socket (`aichatd` uses loopback TCP). Per-daemon OS differences live in the manifest `"windows"` block ([`35-process-runner.md`](35-process-runner.md#per-os-differences)).

## Package roots: bundle and installs

Packages live under two roots (`Config::package_roots()`, `dlabs_config::PackageRoots`). Every package scan (`/api/plugins`, `/api/widgets`, frontend serving, DSystem items, WASM backend load, license resolver, SDK `packages`, supervisor discovery) covers both, bundle first; a slug already found in the bundle shadows a later copy.

| Root | Config | Holds | Writable |
|---|---|---|---|
| Bundle | `workspace_root` (`DLABS_WORKSPACE_ROOT`, else the shipped desktop resources, else the nearest ancestor of the exe/cwd with `plugins/`) | `public/build`, `public/favicon.ico`, `resources/themes`, built-in `plugins/` + `widgets/` | no, when shipped |
| Installs | `install_root` (`DLABS_INSTALL_ROOT` / `config.toml`); the packaged desktop app defaults it to `{data_dir}/workspace` | `plugins/` + `widgets/` installed by DSystem or `dlabs-server package install`, `projects/` | yes |

- Without `install_root` (dev checkout, server, tests) both roots are the same directory, so a checkout behaves as before.
- Built-in = a package in the bundle when the roots differ, or one with `"protected": true` when they are the same. Built-ins cannot be uninstalled, and installing a package with a built-in's slug fails (`PackageError::BuiltinPackage`).
- The packaged desktop app finds its bundle at `{resource_dir}/resources/bundle` (macOS `DLabsOS.app/Contents/Resources/…`, Windows next to the exe, Linux `/usr/lib/dlabs-os/…`); dev builds (`tauri::is_dev()`) ignore it and discover the checkout. `cargo xtask desktop-bundle` assembles that tree into `apps/desktop/resources/bundle/` (gitignored): `vite build`, `public/` files, `resources/themes`, and every `"protected": true` package with the `.dlpkg` layout and a freshly built `wasm32-wasip2` backend.
- Daemons of installed packages resolve `{ROOT}`/`{RUNTIME}` against the install root, so they never write into the bundle.

## Files the app writes

| Path | Written by | Purpose |
|---|---|---|
| `storage/nginx/{domain}.conf` | `NginxService` | Project vhost, included by Nginx master |
| `storage/nginx/{domain}.json` | `NginxService` | Sidecar for the form editor |
| `storage/supervisor/conf.d/server_manager_project_{id}.conf` | `SupervisorService` | One per project: all native processes + `[group:server_manager_project_{id}]` |
| `/opt/homebrew/etc/supervisor.d/{program}.conf` | hand-authored | Outside app control, read-only (`is_external` on `ProjectProcess`) |
| `/etc/hosts` | `HostsService` | `127.0.0.1 {domain}` per project |
| `database/database.sqlite` | Laravel | App state ([`20-database.md`](20-database.md)) |

Writes to `/etc/*` use `sudo -n` on commands whitelisted in `/etc/sudoers.d/server-manager` (created by `install.sh`: `nginx -s reload`/`-t`, `/etc/hosts` wrapper, `brew services restart php@{ver}`); without it the UI fails on password prompts.

## Files the app reads

| Path | Read by | Purpose |
|---|---|---|
| `/opt/homebrew/etc/nginx/nginx.conf` | `NginxController@master` | Master config editor |
| `/opt/homebrew/etc/supervisord.conf` | `SupervisorController` | Global supervisor settings |
| `brew services list`, `supervisorctl status` | `BrewServicesProbe` + `HealthService`, `SupervisorService` | Status |
| `http://127.0.0.1:3030/...` | widget `metrics` (`metricsStore.js`, browser) | CPU/RAM/disk; port from `manifest.daemon.port` |
| `http://127.0.0.1:3032/...` | plugin `dnetadmin` (browser, SSE) | LAN scan. Token required (`storage/daemons/dnetadmin/token`, handed over via `/api/plugins/dnetadmin/config`) |
| `aichatd` `/v1/...` | `AiChatService::sendMessage()` via `Http::` | AI Chat; see [transport](#ai-chat-aichatd-python) |

## Binaries executed

| Binary | Path | Used for |
|---|---|---|
| `nginx`, `supervisorctl`, `brew`, `redis-cli` | `/opt/homebrew/bin/…` (`supervisorctl`: `/opt/homebrew/opt/supervisor/bin/`) | reload/test, process control, services, flush/ping |
| PHP per version | `/opt/homebrew/opt/php@{ver}/bin/php` | Version probe |
| `mariadb` / `psql` | `/opt/homebrew/opt/mariadb/bin/mariadb`, `/opt/homebrew/opt/postgresql@18/bin/psql` | Create/drop DB |
| `p2pd` | `storage/daemons/p2p/p2pd` (`cargo build --release` via `daemon:sync`, gitignored) | P2P kernel |
| `metricsd` | `storage/daemons/metrics/metricsd` (`go build` via `daemon:sync`) | Metrics |
| `dnetadmind` | `storage/daemons/dnetadmin/dnetadmind` (`go build`) | LAN scanner. No sudo (ICMP via datagram socket) but **needs macOS "Local Network" permission** for `.local` names; it attaches to the PARENT, so grant it to `drunnerd`. Without it IP/MAC/vendor work and the daemon reports `mdns_blocked` |
| `arp` / `route` / `networksetup` | `/usr/sbin/arp`, `/sbin/route`, `/usr/sbin/networksetup` | Read by `dnetadmind` (array args, no shell) |
| `arp-guard` | `/usr/local/libexec/dnetadmin/arp-guard` (root:wheel 0755, installed by `plugins/DNetAdmin/provision.sh`, not `daemon:sync`) | DNetAdmin quarantine: the ONLY root part (ARP injection via `/dev/bpf`), spawned by `dnetadmind` via `sudo -n` only while quarantine is active (NOPASSWD in `/etc/sudoers.d/dnetadmin`). Unprovisioned = quarantine no-op |
| `claude` | called by `aichatd`, not Laravel | AI Chat via Claude Agent SDK |

PHP-FPM ports: `9000 + (minor * 10 + patch_minor)` (7.4→9074 … 8.4→9084); 8.5 takes `9000`. Authoritative: `PhpService`.

## Daemons: `{package}/daemon/{slug}` + `storage/daemons/{slug}`

- Source: `{package}/daemon/{slug}/` (tracked, shipped by `widget:pack`); core daemons in `daemons/{slug}/`. Artifacts (binary, `.venv`, sqlite): `storage/daemons/{slug}/`, gitignored.
- `drunnerd` (`127.0.0.1:3034`) runs all of them and rescans manifests, so installs start with no manual step. Contract: [`35-process-runner.md`](35-process-runner.md). Supervisor is only for DWebEnv per-project processes.
- **Package code is not a process.** A package backend runs as WebAssembly inside `dlabs-server` / `dlabs-os`, and its jobs on the in-process worker; there is no listener daemon to restart. Installing, uninstalling or updating a package therefore ends with `POST /api/packages/reload` (the CLI sends it after `package install`/`uninstall`, and `dlabs-server p2p reload` is the same call), which rescans the roots and loads or unloads the affected guests in the running server.
- Without a runner (fresh install, CI, Docker image), `App\Support\DaemonManager` uses `App\Support\Daemon\ServiceManager` (launchd / systemd user / Task Scheduler). In the Docker image Supervisor runs `p2pd`, `p2plisten`, `metricsd`, `aichatd`, `termd`, `dcode-agent` (`.deploy/docker/supervisord.conf`).
- Manifests are read from **three** places: `widgets/{Nama}/manifest.json`, `plugins/{Nama}/manifest.json`, `daemons/{slug}/manifest.json` (core, `kind:"core"`). See [`50-workspace/20-widgets.md`](50-workspace/21-package-daemons.md#daemon-block).
- Tokens (`{ROOT}` `{SOURCE}` `{RUNTIME}` `{HOME}` `{UID}` `{PORT}` `{SOCKET}`) are substituted in `program`, `cwd`, `env`, `build`, `ready`, `health`. `"build"` is a string list or `{"darwin":[...],"linux":[...],"windows":[...]}`. `runtime`: `go`, `python`, `rust`.

**Changing source rebuilds nothing by itself.** `build()` skips when the `ready` artifact exists. After editing Go/Rust/Python run `php artisan daemon:sync --slug={slug} --force`, then `drunnerd restart {slug}`; "built" output without `--force` is not proof, check binary mtime or curl.

### p2p (`p2pd`, Rust): CORE

| Path | Purpose |
|---|---|
| `daemons/p2p/src/*.rs`, `Cargo.toml`, `manifest.json` | Source (iroh + iroh-gossip + Automerge); manifest with no owning package (`kind:"core"`) |
| `storage/daemons/p2p/p2pd` | Build output |
| `identity.key` | ed25519 node identity; 0600, **never copy between machines** |
| `enc.key` | X25519 mailbox/doc key; 0600, as secret as `identity.key` |
| `config.json` | Fully rewritten by `P2pService::writeDaemonConfig()` with a fixed key set. **Put nothing else here (erased every boot)**; extra settings via ENV in the plist |
| `pinned_contacts.json`, `trusted_contacts.json`, `local_names.json`, `liveness.json` | Local **non-CRDT** stores, deliberately not merged |
| `mailbox_seen.json` | `(app,id)` anti-replay dedupe state |
| `contacts.automerge`, `docs/`, `feed/`, `mailbox/`, `incoming/` | CRDT data & pipe queues |
| `custody/` | Bytes held for others (`{custody_id}.bin` + signed `.json`); cap 2 GB via ENV `P2P_CUSTODY_MAX_BYTES` in the plist (not `config.json`); see [`50-workspace/70-p2p/10-transport-api.md`](50-workspace/70-p2p/10-transport-api.md) |
| `storage/logs/drunner/p2p*.log` | Runner-rotated logs |

Browser uses `ctx.p2p` (SSE + HTTP `127.0.0.1:3040`); Laravel uses `P2pService`/`p2p:listen`. Contract: [`50-workspace/70-p2p/`](50-workspace/70-p2p/README.md).

**Re-codesign after a `--force` rebuild on macOS Apple Silicon.** The build overwrites the binary without signing; the process then fails to spawn silently with `OS_REASON_CODESIGNING` (healthz `000`, restart loop). After each `daemon:sync --slug=p2p --force`: `xattr -c storage/daemons/p2p/p2pd && codesign --force -s - storage/daemons/p2p/p2pd`, `drunnerd restart p2p`, and confirm `healthz` is `200` (a first deploy sometimes passes without re-sign).

### metrics (`metricsd`, Go)

Source `widgets/Metrics/daemon/metrics/{main,collector,store}.go`; binary `storage/daemons/metrics/metricsd`; ring buffer `storage/daemons/metrics/metrics.sqlite`; logs `storage/logs/drunner/metrics*.log`; `deploy/nginx-metrics.conf` is a reference-only proxy template.

### ai-chat (`aichatd`, Python)

| Path | Purpose |
|---|---|
| `widgets/AiChat/daemon/ai-chat/{main,config,session_manager,claude_client,auth}.py`, `requirements.txt` | Source (fastapi, uvicorn, claude-agent-sdk, python-dotenv) |
| `widgets/AiChat/daemon/ai-chat/.env` | `CLAUDE_CODE_OAUTH_TOKEN` (from `claude setup-token`): **fallback only**, not Laravel's `.env` |
| `storage/daemons/ai-chat/.venv/` | Created by `daemon:sync`, gitignored |
| `storage/daemons/ai-chat/aichatd.sock` | Unix socket (POSIX) |
| `storage/logs/drunner/ai-chat*.log` | Runner-rotated logs |

**Transport:** Laravel reaches `aichatd` only through `App\Support\AichatdTransport`, by config: Unix socket on POSIX (isolation without a local port; `AICHATD_SOCKET` in `config/services.php`, default `storage/daemons/ai-chat/aichatd.sock`) or loopback TCP on Windows (CPython there has no `AF_UNIX`; port from the manifest `"windows"` block, `config('services.aichatd.port')`). Never from the browser. Endpoint contract: `widgets/AiChat/daemon/ai-chat/README.md`.

### `claude` CLI credentials

Primary: the **macOS Claude login** (Keychain generic-password `Claude Code-credentials`, from `claude login`). `CLAUDE_CODE_OAUTH_TOKEN` in the daemon `.env` is a **fallback**, and the daemon enforces that: the CLI ranks the token **above** the Keychain, so `config.py` **pops** it from `os.environ`, and `auth.py` injects it per connection via `ClaudeAgentOptions.env` only after Keychain fails. `dcode-agent` has an identical `auth.py`.

`GET /healthz` reports `auth: "keychain"` or `"fallback_token"` plus `fallback_token_configured`; falling back writes one `WARNING` to `storage/logs/drunner/ai-chat-error.log`.

**The daemon process MUST have `USER` in its env.** The CLI finds credentials by `security find-generic-password -a <account> -s <service>` with the account from the process user. `drunnerd` builds child env **from scratch** (`supervise/process_unix.go`), so `USER` is absent unless declared, and the CLI reports `Not logged in · Please run /login` with a healthy login. `auth.py` always injects `USER` (and `HOME` if empty). Measured with `claude -p` in a clean env: `HOME` only fails; `USER` only and `HOME`+`USER` succeed.

**`Not logged in` with an active login** means the CLI could not **find/read** credentials (marker: `duration_api_ms: 0`, API never called). Check the daemon's env first (`ps -Eww -p <pid>`). A running interactive session proves nothing (credentials in memory). Not causes: a Keychain `access:` block listing only `/usr/bin/security` is **normal**; re-running `claude login` or recreating the item changes nothing if `USER` is missing.

**Processes that exec a Keychain-sensitive CLI must not come from `fork()`.** A forked process loses its XPC connection to `securityd`, so `claude` exec'd from a request handler fails with "Not logged in" though it works in Terminal (proven by isolated launchd experiments; purely `fork()`). Such calls must come from a non-forking process: `php artisan queue:work database` or an independent daemon (`aichatd`, run by `drunnerd`, itself spawned directly by launchd); Supervisor also works. Confirmed with `dcode-agent` and an empty token.

## launchd locations (server.test itself)

Served by `php artisan octane:start --server=frankenphp --host=127.0.0.1 --port=5758 --admin-port=2019 --caddyfile=<repo>/deploy/caddy/Caddyfile --workers=8 --max-requests=500` (per `deploy/launchd/com.dlabs.server-test.plist`; `--host` is kept only for Octane's port-availability check, the Caddyfile `bind` sets the real address; `OCTANE_BIND_HOST` is in the plist env) as a **LaunchAgent** (not root, so `storage/` and `database.sqlite` stay user-owned). `--admin-port` is **required** below port 8000 (Caddy admin port is `2019 + (port - 8000)`, negative otherwise). Five templates in `deploy/launchd/`; `deploy/service.sh` manages only the first **three** (`LABELS`): don't assume `service.sh restart` touches `p2p-listen` or the runner.

| Path | Purpose |
|---|---|
| `deploy/launchd/com.dlabs.server-test.plist` | HTTP server |
| `deploy/caddy/Caddyfile` | Decides the listen address (`--host` is ignored for frankenphp): [`00-architecture.md`](00-architecture.md#listen-address-our-own-caddyfile-not---host) |
| `…server-test-queue.plist` | Queue worker; **required for `RebuildAssetsJob`** (`plugins/DSystem/Jobs/`) and the pattern for any CLI needing Keychain access |
| `…server-test-p2p-listen.plist` | `p2p:listen` (absorbs `p2pd` SSE: identity, license/catalog feeds, order mailbox). Not in `service.sh` |
| `…server-test-reverb.plist` | `reverb:start`, realtime window-layout sync (`window-layout` channel, [`50-workspace/00-desktop-kernel.md`](50-workspace/00-desktop-kernel.md)); `REVERB_PORT` in `.env`, localhost only |
| `…server-test.runner.plist` | `drunnerd`; stopping it stops every daemon. Not in `service.sh` |
| `~/Library/LaunchAgents/com.dlabs.server-test*.plist` | Working copies (`deploy/service.sh install`) |
| `deploy/service.sh` | `launchctl` wrapper: `install\|uninstall\|start\|stop\|restart\|status` |
| `storage/logs/launchd-server-test*.log` | Service stdout/stderr |

Package daemons have no plist. `DaemonManager::renderPlist()` still runs daemons on machines with no runner.

**Trap:** `nginx.conf` has `include servers/*;` with no extension filter. Move a disabled vhost entirely OUT of `servers/` (renaming to `.disabled` is not enough) or nginx reports "conflicting server name".
