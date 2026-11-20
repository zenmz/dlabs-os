# Folder Structure & Naming

Repo layout and naming rules. The actual folders are the source of truth; controller/command tables are per-family summaries (enumerations drift). Plugin architecture: [`50-workspace/README.md`](50-workspace/README.md).

## Top-level tree

```
server.test/
├── app/
│   ├── Commerce/              # Cross-vertical order primitives (SigningKey, VerifyResult, Order/)
│   ├── Console/Commands/      # Core artisan commands (package, daemon, theme, license:catch-up, p2p:listen,
│   │                          # p2p:blob-pins:sync); domain commands live in their package
│   ├── Contracts/             # Boundary interfaces (ProjectDomainResolver, InstalledSurfaces, CodeWorkbench, ProjectTracker)
│   ├── Events/, Listeners/, Jobs/
│   ├── Http/Controllers/      # Thin: base + Workspace/ (desktop shell, preferences, lock, p2p, licensing)
│   ├── KeyVault/              # Signing-key custody: HotKeyVault, Argon2id envelope, MachineId, unlock trait.
│   │                          # Root ceremony lives in DMarketIssuance
│   ├── Licensing/             # License GATE (keyless): canonical, cert, governance, fold, verifier, store, runtime
│   ├── Mcp/                   # Laravel as MCP server (Servers/ + Tools/)
│   ├── Models/                # Project, Setting, User
│   ├── Services/              # Shared services (Database/AiConfig/Lock/P2p + Concerns/)
│   ├── Support/               # Default contract impls, DaemonManager, PluginManager/WidgetManager, PluginPackager,
│   │                          # PluginLifecycle, McpToolRegistry, *Layout, ThemePackager, PinnedBlobRegistry,
│   │                          # CodeRootRegistry, Canonical (domain-neutral canonical encoding + ed25519)
│   ├── Widgets/               # Optional widget backends (scanned by WidgetManager)
│   └── Providers/
├── bin/install.sh             # Idempotent setup, macOS + Linux
├── database/migrations/       # Core migrations; plugin/widget/package migrations live in their folders (see 20-database.md)
├── deploy/                    # nginx-metrics.conf (reference), caddy/Caddyfile, launchd/ (5 templates),
│                              # newsyslog/, service.sh (does NOT touch runner or p2p-listen plists)
├── docs/
├── plugins/{Nama}/            # One folder per dock plugin (PascalCase; slug in manifest): flat PHP at root
│                              # (PSR-4 App\Plugins\{Nama}), frontend/, daemon/{slug}/, config/, Tests/, docs/,
│                              # manifest.json, README.md. Folder = its .zip = its repo. List = scan of manifests.
├── widgets/{Nama}/            # Same structure (PSR-4 App\Widgets\{Nama})
├── daemons/                   # CORE daemon source only; package daemons live in {package}/daemon/{slug}/
│   ├── drunner/               # Go runner (drunnerd)
│   └── p2p/                   # Rust P2P kernel (p2pd)
├── resources/
│   ├── views/workspace/index.blade.php  # Only view: mounts the Svelte desktop
│   ├── css/app.css            # Tailwind entry
│   ├── js/kernel/             # desktop/ (window manager, dock, dialog), components/, lib/, license/, p2p/ (ctx.p2p)
│   ├── themes/{slug}/         # Pure-CSS skins (manifest kind:theme), injected at runtime
│   └── assets/
├── routes/                    # web.php (requires desktop.php), desktop.php, ai.php, channels.php, console.php
├── storage/                   # nginx/, supervisor/conf.d/, daemons/{slug}/ (artifacts, gitignored),
│                              # logs/drunner/{slug}*.log (rotated by the runner)
├── tests/                     # Feature/ (incl. DocsBoundaryTest), Unit/, Pest.php, TestCase.php
└── composer.json, package.json, phpunit.xml, vite.config.js
```

Skip when exploring: `vendor/`, `node_modules/`, `storage/daemons/`, `.git/`, `storage/framework/`, `storage/logs/`, `bootstrap/cache/`, `public/build/`, `database/database.sqlite`.

## Repositories and untracked data

- Core is `dlabs-os/core`; built-in packages (`"protected": true`) live inside it.
- Core does not record non-built-in packages: a custom package is a standalone repo inside `plugins/{Nama}` / `widgets/{Nama}`, ignored by the core `.gitignore`. No submodules, so core never syncs gitlinks per package commit.
- Client working data and local credentials are untracked (`/.dlabs/`, `/storage/dmigrasi/`) so they can't leak via a wrong remote. The old monorepo is archived.
- Package repo name = folder name ([`50-workspace/10-plugins.md`](50-workspace/10-plugins.md)).

## `app/` breakdown

### Controllers (`Workspace\`)

| File | Scope |
|---|---|
| `Controller.php` | Base |
| `DesktopController.php` | Renders `/` (Svelte mount + boot state `window.__DLABS_BOOT__`) |
| `PluginController.php` | `GET /api/plugins` |
| `UnsplashController.php` | Unsplash proxy for the background picker |
| `{DesktopPreferences,DockOrder,SidebarWidth,WidgetLayout,WindowLayout,Theme}Controller.php` | Persist preferences/layout in `settings` |
| `{Lock,Onboarding}Controller.php` | PIN lock + welcome wizard |
| `P2pController.php` | Browser → `p2pd` bridge |
| `LicensingController.php` | `GET/POST /api/licenses/*` |

Web-env controllers are in `plugins/DWebEnv/Http/Controllers/`; `AiChatController` in `widgets/AiChat/Http/Controllers/`.

### Models and services

| File | Notes |
|---|---|
| `Models/Project.php` (`projects`) | Relations `processes`/`workspaces`/`domains`/`rootDomain` are registered by DWebEnv via `resolveRelationUsing()`; accessor `domain` goes through `ProjectDomainResolver` |
| `Models/Setting.php`, `Models/User.php` | `settings`; `users` (auth unused) |
| `Services/DatabaseService.php` | Create/drop/reset MariaDB & PostgreSQL DBs + `connectionFor()` (DWebEnv and DTabula) |
| `Services/AiConfigService.php`, `AiOneShotService.php` | AI settings CRUD (AiChat); one-shot AI calls |
| `Services/LockService.php` | PIN ([`50-workspace/60-lock-onboarding.md`](50-workspace/60-lock-onboarding.md)) |
| `Services/P2pService.php`, `P2pAgentService.php` | HTTP client to `p2pd`; agent path |
| `Services/Concerns/MemoizedCache.php` | In-request cache for expensive shell calls |

Server-management services (`Nginx/Supervisor/Health/Php/Hosts/Mkcert/EnvGlobal/BrewServicesProbe/Project/Redis`) and model `Workspace` belong to `plugins/DWebEnv/`; `AiChatService` to `widgets/AiChat/`.

### `widgets/` and `plugins/`

- `widgets/{Nama}/`: optional backend (`{Nama}ServiceProvider.php` + `routes.php`, `Http/`, `Services/`, `Models/`, `Mcp/Tools/`, `database/migrations/`); a frontend-only widget needs just `manifest.json` + `frontend/`. Catalog = `widgets/*/manifest.json`.
- `plugins/{Nama}/`: `manifest.json` + provider + `routes.php` + `Http/Controllers/` + optional `Models/`, `Services/`, `database/migrations/`, `frontend/`, `daemon/{slug}/`. Scanning: `app/Support/PluginManager.php`; zip: `app/Support/PluginPackager.php`.

### Commands (`app/Console/Commands/`)

Terms: **pack** (zip), **install**, **uninstall**.

| Command | Notes |
|---|---|
| `plugin:pack {slug}` / `plugin:install {zip}` / `plugin:uninstall {slug} [--force] [--purge]` | Logic in `PluginPackager.php` |
| `widget:pack {slug}` / `widget:install {zip}` (then `daemon:sync`) / `widget:uninstall {slug} [--force] [--purge]` (then `daemon:sync --purge`) | |
| `theme:{pack,install,uninstall}` | Skins, no asset rebuild |
| `daemon:sync {--slug=} {--purge} {--dry-run} {--abaikan-runner}` | Builds artifacts, tells `drunnerd` to reload; descriptors only for slugs the runner does NOT hold (`DaemonManager`, `Runner`; [`35-process-runner.md`](35-process-runner.md)) |
| `p2p:listen` (`P2pListen.php`) | Absorbs `p2pd` SSE into Laravel (identity, license/catalog feeds, order mailbox) |

License/marketplace families (`catalog:*`, `package:*`, `listing:*`, `market:order:*`, `market:receipt:*`, `merchant:*`, `license:catch-up`) aren't enumerated; use `php artisan list` ([`60-licensing/`](60-licensing/README.md)). Commands have **three origins**: core, `plugins/DMarketIssuance/` (`key:*`, `license:bundle:*`, `order:*`), and plugins (`governance:*` in `plugins/DMarketGovernance/Console/Commands/`).

## Naming conventions

| Layer | Pattern | Example |
|---|---|---|
| Controller | `{Feature}Controller` | `DWebEnvProjectController` |
| Service | `{Domain}Service` | `NginxService` |
| Service trait | `Concerns/{Trait}` | `Concerns/MemoizedCache` |
| Model | `{Entity}` singular | `Project`, `Workspace` |
| Test | `{Subject}Test` | `ProjectManagerTest` |
| Migration | `{timestamp}_{snake_action}_{table}_table.php` | tables snake_case plural |

**Frontend:** Svelte. Entries: `resources/js/kernel/desktop/main.js` (mounts `#desktop`), `plugins/{Nama}/frontend/main.js` (code-split; contract `mount(container, ctx)`/`unmount()`), `resources/css/app.css`. Build output `public/build/`.

**Routes:** core `routes/web.php` only requires `routes/desktop.php` (`/`, `/api/plugins`, `/api/unsplash`, `/api/ai-chat`), all in group `web`. Plugin routes load via `loadRoutesFrom()` in `{Nama}ServiceProvider` (prefix `api/plugins/{slug}`), **outside** `web`: route-model binding needs explicit `SubstituteBindings`, and they are guarded by `browser.origin` ([`00-architecture.md`](00-architecture.md#rules)). Non-standard actions: explicit `post/put/delete` + `->name('namespace.action')`.

**Tests (Pest):** `tests/Feature/{Domain}Test.php` (HTTP), `tests/Unit/{Service}Test.php`. Package tests live in `plugins/{Nama}/Tests/{Feature,Unit}/` (namespace `App\Plugins\{Nama}\Tests\…`; `phpunit.xml` scans `plugins/*/Tests` and `widgets/*/Tests`). The Pest `TestCase` binding in `tests/Pest.php` **must name package directories too**, or function-style package tests run without a Laravel app (`Target class [config] does not exist`). Scope follows what you touch: core → `composer test:core`; one package → `php artisan test plugins/{Nama}/Tests`; `composer test` only on request.

**Runtime files:** vhost `storage/nginx/{domain}.conf` + `.json`; supervisor `storage/supervisor/conf.d/{program}.conf`; deploy `deploy/launchd/*.plist`; package daemon source `{package}/daemon/{slug}/` (shipped by `plugin:pack`/`widget:pack`); artifacts `storage/daemons/{slug}/`; logs `storage/logs/drunner/{slug}*.log`.
