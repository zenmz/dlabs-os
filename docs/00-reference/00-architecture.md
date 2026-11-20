# Architecture

Components, request flow, layering rules of the Laravel core. Layout: [`10-structure.md`](10-structure.md); schema: [`20-database.md`](20-database.md).

## Components

| Component | Form | Role |
|---|---|---|
| Web app | Laravel 13.8 (PHP 8.3+) | Control plane: UI + API, all system orchestration |
| Internal DB | SQLite (`database/database.sqlite`) | App state |
| Frontend | Svelte + Tailwind 4 + Vite, island architecture, desktop at `/` | Personal workspace; per-app plugins ([`50-workspace/README.md`](50-workspace/README.md)) |
| `metricsd` | Go (`widgets/Metrics/daemon/metrics/`), widget `metrics` | CPU/RAM/disk sampling, SQLite ring buffer, SSE |
| `aichatd` | Python FastAPI (`widgets/AiChat/daemon/ai-chat/`), widget `ai-chat` | One `ClaudeSDKClient` session per AI Chat conversation; Laravel only |
| `p2pd` | Rust (`daemons/p2p/`; iroh + iroh-gossip + Automerge), **core-owned** (`kind:"core"`) | Node-to-node fabric: 1:1 mailbox, pubsub topic, CRDT doc, append-only feed + contact directory. **Domain-blind.** HTTP `127.0.0.1:3040` ([`50-workspace/70-p2p/`](50-workspace/70-p2p/README.md)) |
| Reverb | Laravel Reverb (own LaunchAgent) | Realtime tab sync (layout, entitlement/order changes); localhost |
| `drunnerd` | Go (`daemons/drunner/`, `kind:"core"`) | Runs all package daemons from manifests; `127.0.0.1:3034`; the only thing launchd runs at this layer ([`35-process-runner.md`](35-process-runner.md)) |
| App server | FrankenPHP (Go + embedded PHP), Octane worker mode, launchd | `http://localhost:5758`; `deploy/service.sh` |
| Nginx, MariaDB, PostgreSQL, Redis, PHP-FPM 7.4–8.5 | Homebrew | Managed targets for projects, not dependencies of this app |
| Supervisor | Homebrew | Host: only DWebEnv per-project processes. In the Docker test image it runs the daemons ([`70-docker-test-harness.md`](70-docker-test-harness.md)) |

## Request flow

```mermaid
flowchart LR
    U[Browser] -->|http://localhost:5758| PA[FrankenPHP + Octane, launchd]
    PA --> L[Laravel]
    L -->|read/write| S[(SQLite)]
    L -->|shell exec| BREW[brew services]
    L -->|shell exec| SUP[supervisorctl]
    L -->|file write| NGCONF[storage/nginx/*]
    L -->|file write| HOSTS[/etc/hosts]
    U -.->|SSE direct, CORS| MD[metricsd]
    MD -->|sample| SYS[CPU/RAM/disk]
    MD -->|persist| MDB[(metricsd SQLite)]
    L -->|HTTP probe| MD
    L -->|Unix socket / loopback TCP| AICHATD[aichatd]
    AICHATD -->|ClaudeSDKClient| CLAUDE[claude CLI]
    U -.->|ctx.p2p, SSE| P2PD[p2pd]
    L -->|P2pService, HTTP| P2PD
    P2PD <-->|iroh QUIC| PEER[Other DLabsOS node]

    U2[Browser] -->|http://{project}.test| N[Nginx]
    N -->|fastcgi| F[PHP-FPM]
    F --> PJ[Other project app]
```

Laravel is the control plane: every action is a shell call to a Homebrew tool plus a config file written to a standard location.

## Daemon access patterns

Daemons live in their package (`{package}/daemon/{slug}/`) or, if core-owned, `daemons/{slug}/`, and run under `drunnerd`. Access patterns differ by security profile; do not unify them.

| Pattern | Example | Why |
|---|---|---|
| Browser ↔ daemon direct | `metricsd` (SSE) | High-frequency stream; Laravel adds a hop |
| Laravel ↔ daemon only | `aichatd` | Holds credentials/session orchestration; never exposed to the browser |
| Both, via SDK | `p2pd` | Frontend `ctx.p2p`, backend `P2pService` |

The installed daemon list is a scan of `"daemon"` blocks in `widgets/*`, `plugins/*`, `daemons/*` manifests; docs don't enumerate it.

## Control plane does not depend on what it manages

The app manages Redis/MariaDB/PostgreSQL/PHP-FPM/Nginx, so its own runtime uses none of them (a panel that dies with the service it must repair is useless). Hardcoded in the production `.env`, never switch to `redis`:

| Concern | Choice |
|---|---|
| Web serving | FrankenPHP via Octane (core stays Laravel) |
| DB | SQLite (not MariaDB) |
| Session + cache | `file` (not Redis) |
| Queue | `database` (SQLite) |

The Redis browser feature connects to the managed Redis, a target not a dependency.

### Web serving: FrankenPHP

Single Go binary `./frankenphp` (PHP 8.5 ZTS + Caddy), downloaded by `php artisan octane:install --server=frankenphp`, **gitignored**. launchd runs `php artisan octane:start --server=frankenphp --host=127.0.0.1 --port=5758 --admin-port=2019 --caddyfile=… --workers=8 --max-requests=500` (`deploy/launchd/com.dlabs.server-test.plist`). Worker mode boots Laravel once (~2.5 ms warm), so code must stay worker-safe: no singleton/scoped/static-mutable state, no Laravel SSE. `metricsd` stays independent.

### Listen address: our own Caddyfile, not `--host`

`octane:start --host=127.0.0.1` has **no effect** for frankenphp: Octane builds the site address as `"http://:$port"` (`StartFrankenPhpCommand::handle()`), so Caddy binds ALL interfaces, exposing the workspace (PTY terminal, file explorer, git actions) to the LAN. The plist passes `--caddyfile=deploy/caddy/Caddyfile`, an Octane stub copy plus `bind {$OCTANE_BIND_HOST:127.0.0.1}`; `bind` leaves host matching alone, so `http://server.test:5758` still works (changing the site address to `http://127.0.0.1:5758` would reject Host `server.test`).

- Cross-machine test: `OCTANE_BIND_HOST=0.0.0.0` in the plist `EnvironmentVariables`, `deploy/service.sh restart`, revert after.
- The Caddyfile is a copy: reconcile it on every `laravel/octane` upgrade.

## Layers inside Laravel

Web-env logic lives in plugin DWebEnv, not core.

```
routes/web.php → routes/desktop.php   core: desktop shell + plugin/AI/unsplash API only
plugin routes (plugins/*/routes.php, via {Nama}ServiceProvider)
   ↓
plugin Controllers (plugins/DWebEnv/Http/Controllers/)   thin: validate → delegate → respond
   ↓
plugin Services (plugins/DWebEnv/Services/)   business logic + shell calls
   ↓
Models (app/Models/ + plugins/DWebEnv/Models/) + SQLite
```

### Core has zero dependency on plugins and widgets

No `use App\Plugins\*` in `app/`; packages must be removable without opening the core. Cross-boundary needs use:

| Mechanism | Members |
|---|---|
| Interfaces (`App\Contracts\`) | `ProjectDomainResolver` (null by default, DWebEnv implements), `InstalledSurfaces`, `PayloadVault`, `CodeWorkbench`, `ProjectTracker` |
| Events | `CertRevoked`, `AuthorityEventStored` |
| Registries | `McpToolRegistry`, `PinnedBlobRegistry`, `CodeRootRegistry` |

Plugin domain logic never lives in `app/Services/`. What stays there: `DatabaseService` (also DTabula), `AiConfigService` (AiChat), `LockService`, `AiOneShotService`, `P2pService`/`P2pAgentService`, trait `Concerns/MemoizedCache`.

### What stays in core

Only what EVERY node needs; the only marker of a built-in package is `"protected": true`.

| Subsystem | Purpose |
|---|---|
| `app/Licensing/` | License gate and entitlements ([`60-licensing/`](60-licensing/README.md)) |
| `app/KeyVault/` | Signing-key custody (buyers, DWallet) |
| `app/Commerce/` | Order substrate shared by both verticals |
| `app/Mcp/` | Laravel as MCP server ([`50-workspace/50-mcp-tools.md`](50-workspace/50-mcp-tools.md)) |

Domain verticals are standalone packages: `plugins/DMarket/` (what is sold, release bytes), `plugins/DMarketGoods/` (physical goods), `plugins/DWallet/` (metal ledger), and headless `DMarketIssuance`/`DWalletIssuance` (all signing tooling), which **never ship** to non-issuer machines. To notify a package, core emits an event or reads a registry; it never calls a package class. Concrete desktop features (metrics, greeting, ai-chat) are widget packages ([`50-workspace/20-widgets.md`](50-workspace/20-widgets.md)).

### Code workbench and project tracker

- Code tooling takes tasks from other packages via core contract `App\Contracts\CodeWorkbench`; allowed repos are registered in `App\Support\CodeRootRegistry`; `projects` rows are created lazily. This avoids plugin-to-plugin dependencies.
- Tasks sync both ways between code tool and tracker via `CodeWorkbench` and `ProjectTracker`.
- `ProjectTracker::plantWork` plants modules/tasks with deterministic ULIDs, idempotent per `origin_ref`.

### Rules

- Controllers stay thin; `exec`, `shell_exec`, or file parsing there is a smell, move it to a service.
- Services are DI'd via constructor; expensive shell calls are cached with `app/Services/Concerns/MemoizedCache.php`.
- Sensitive writes (Nginx reload, `/etc/hosts`) use `sudo -n` on commands whitelisted in `/etc/sudoers.d/server-manager`.
- `nikic/php-parser` is a runtime dependency in the core `composer.json` (static AST analysis without executing foreign code).
- All API routes outside the `web` group go through one middleware, `App\Http\Middleware\VerifyBrowserOrigin` (alias `browser.origin`), against cross-site requests with no session or form token.

## In repo vs on the host

| In repo | On the host |
|---|---|
| Laravel code, `deploy/launchd/com.dlabs.server-test*.plist` templates | Working copies in `~/Library/LaunchAgents/` |
| Daemon source (`{package}/daemon/{slug}/`, `daemons/{slug}/`) | Artifacts `storage/daemons/{slug}/` (binary/`.venv`/socket/sqlite/P2P stores; gitignored) |
| `storage/supervisor/conf.d/*.conf`, `storage/nginx/{domain}.{conf,json}` | Running Supervisor processes, Nginx vhosts (`/opt/homebrew/etc/nginx/servers/`), `/etc/hosts` entries, project DBs, Redis, PHP-FPM |
| `"daemon"` block in manifests (package or `daemons/{slug}/`) | `drunnerd` units (from manifest scan), sudoers |
| `database/database.sqlite`, `widgets/AiChat/daemon/ai-chat/.env` (optional `CLAUDE_CODE_OAUTH_TOKEN`; fallback is Keychain) | metricsd SQLite, `aichatd` socket/TCP |

Full inventory: [`30-runtime-paths.md`](30-runtime-paths.md).

## Assumptions

- Single user, localhost, macOS (Linux and Windows via native bundle). No auth/RBAC/multi-tenancy; `users` exists but gates nothing.
- Homebrew at `/opt/homebrew/` (Intel needs adaptation). Sudoers is set up by `install.sh`.
- Direction: a native OS desktop UI. The Svelte web UI defines the UX contract, event architecture, and kernel API; invest in platform architecture, not browser-specific tricks.

## Rejected alternatives

- Redis or MariaDB for the control plane's cache/session/queue/DB: the panel would die with the service it repairs.
