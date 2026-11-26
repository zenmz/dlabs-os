# Plugin System

Plugins are dock apps launched into windows (vs [widgets](20-widgets.md)). No concrete plugin catalog here: catalog = `plugins/*/manifest.json` (also `GET /api/plugins`); detail in `plugins/{Name}/README.md` (ships with `plugin:pack`).

## Mount contract

Every `main.js` **must** export `mount(container, ctx)` and `unmount(container)` (same element as `mount`; multi-window packages keep one instance per container).

| `ctx` field | Meaning |
|---|---|
| `windowId`, `apiBase` | Window id; `/api/plugins/{slug}`. |
| `theme` | `'light'`/`'dark'` at open ([Theme](00-desktop-kernel.md#theme-darklightauto)). |
| `ui` | `{ confirm, dialog, toast, pip }` ([dialogs](00-desktop-kernel.md#dialogs-and-confirmation-ctxui)). |
| `window` | `setStatus`/`clearStatus`, `inspector.*`, `onArgs`, `close`, `setArgs`, `setTitle` ([chrome](00-desktop-kernel.md#window-chrome-footer--inspector-ctxwindow)); plugins draw no status bar/detail panel. |
| `args` | Plain data from the opener, `null` if none. |
| `openWindow(opts)` | Open another plugin's window; plain-data `args` + `instanceKey` for multi-instance. |
| `openIntent(intent)` | Open an `open_intent {slug, args}` (e.g. from a ScheduleSource item): kernel slugs (`core.tasks` opens the task dialog on `args.task`) or an installed plugin or widget window slug (its window with `args`); `false` when malformed or not installed (`kernel/lib/openIntent.js`, `desktop/intentStore.js`). `canOpenIntent(intent)` resolves the same answer after the plugin list has loaded, to hide links to missing apps. |
| `p2p` | Shared SDK ([`70-p2p/`](70-p2p/README.md)). |
| `license` | `{ status, require, refresh, onChange, openMarket }` ([`60-licensing/`](../60-licensing/README.md)); manifest `license.required` is gated BEFORE `mount()`. |
| `t` / `i18n` | `scopedT(slug)`; `{ locale, availableLocales, setLocale }` ([`90-i18n.md`](90-i18n.md)). |
| `assistant` | `{ available(), mount(el, {scope, focus, onTurnEnd}) → {ready, destroy} }`: the assistant chat of the widget whose `embed` surface `provides: "assistant"`, mounted in `el` (e.g. the inspector body) and confined to `scope {provider, ref, label?}`; `focus` (e.g. the selected item, fixed for that mount) rides along each turn without splitting the chat history, `onTurnEnd` runs after each reply so the host can reload. The scope is pinned to the chat session at its first send. The backend asks `App\Support\AssistantScopeRegistry` for the context block (a package registers `provider => fn(array $ref, array $focus)` in `boot()`, answering a string, or `{text, peer_content: true}` when it holds member-written text, which marks the chat) and answers 422 when it is unknown. A package tool learns the calling chat's scope from `AssistantScopeRegistry::current()`, so it can refuse to act outside it. `available()` is false without such a widget; `ready` rejects with `error.code` `unavailable`, `unlicensed`, or `no_scope` (a mount without `scope.provider`/`scope.ref`), for the host to word. |

### `compat.min_kernel` per feature

`kernel_version` is in `config/workspace.php`. A package using a feature declares at least that `compat.min_kernel`, unless it guards the call.

| Kernel | Feature | Guarded call keeps old `min_kernel`? |
|---|---|---|
| 1.2.0 | Flat package layout | every package declares ≥ `"1.2.0"` |
| 1.3.0 | Route alias `browser.origin` (older kernels fail to load the routes) | no |
| 1.4.0 | `ctx.window.onArgs(cb)` ([semantics](00-desktop-kernel.md#args-for-an-open-window-ctxwindowonargs)) | yes: `ctx.window.onArgs?.(…)` |
| 1.5.0 | `unmount(container)`, `ctx.window.close()`, `setArgs(args)`, chat card registry ([windows](00-desktop-kernel.md#one-shot-windows-ctxwindowclose-and-unmountcontainer), [cards](00-desktop-kernel.md#chat-card-registry-frontendcardsjs)) | `close?.()` yes; `frontend/cards.js` or registry rendering needs `"1.5.0"` |
| 1.6.0 | `ctx.window.setTitle(title)` ([title](00-desktop-kernel.md#window-title-ctxwindowsettitle)); `<Kanban>` slot `footer` (`let:column`) | yes: `setTitle?.(…)` |
| 1.7.0 | `ctx.assistant` (embedded assistant chat with a scope) | yes: `ctx.assistant?.available?.()` |

## Package layout

One plugin = **one folder** = its `.zip` = its repo. The package owns its config, tests, daemon, and docs.

```
plugins/{Name}/
├── manifest.json                 # slug, name, backend (= this folder name), icon, width, height
├── README.md                     # ships with plugin:pack
├── {Name}ServiceProvider.php     # routes (+ migrations, + contract bindings)
├── routes.php                    # mounted at /api/plugins/{slug}/*
├── Http/Controllers/  Models/  Services/  database/migrations/  config/   # optional parts
├── Tests/{Feature,Unit}/         # optional, run by the host
├── docs/                         # optional
├── frontend/
│   ├── App.svelte
│   ├── cards.js                  # optional — chat card kinds
│   └── main.js                   # mount / unmount
└── daemon/{daemonSlug}/          # optional ([21-package-daemons.md](21-package-daemons.md))
```

- PHP is **flat at the package root**: PSR-4 `"App\\Plugins\\": "plugins/"` maps `App\Plugins\{Name}\…` to `plugins/{Name}/…` with no extra runtime autoloader.
- Folder name = **PascalCase**, repeated in manifest `backend` (a slug cannot be turned back into the folder name); the installer uses it.
- `PluginManager` (`app/Support/PluginManager.php`) scans `plugins/*/manifest.json` (`GET /api/plugins`) and `plugins/*/{Name}ServiceProvider.php` (auto-registered from `AppServiceProvider::register()`). Providers also bind core contracts (DWebEnv binds `ProjectDomainResolver`) and register relations via `resolveRelationUsing()`.
- Domain code belongs to the package, not `app/`; core has zero dependency on plugins (uninstalling DWebEnv falls back to `NullProjectDomainResolver`).
- `system-monitor` is a `kind:'window'` surface of the `metrics` widget, not a dock plugin.

## Routes

### Route model binding needs explicit middleware

`routes.php` loads via `loadRoutesFrom()` outside the `web` group, so `{project}` does **not** resolve to a model: `$project` silently becomes an empty `new Project()`. Add `Illuminate\Routing\Middleware\SubstituteBindings::class` to the plugin route group. Query-string-only plugins (DTabula) are unaffected.

### Browser routes must use the origin guard

Package routes are outside `web`, so **no CSRF**. Every group called by the browser must install core middleware `App\Http\Middleware\VerifyBrowserOrigin` (alias `browser.origin`), not a per-package copy.

```php
Route::prefix('api/plugins/{slug}')
    ->middleware(['browser.origin', SubstituteBindings::class])
    ->group(function () { /* browser routes */ });
```

| Request state | Result |
|---|---|
| `Sec-Fetch-Site: same-origin` / `none` | pass |
| `Sec-Fetch-Site` other value (case-insensitive) | 403 |
| `Sec-Fetch-Site` absent, `Origin: null` | 403 for state-changing methods; GET/HEAD/OPTIONS pass |
| `Sec-Fetch-Site` absent, `Origin` present | pass only if scheme+host+port equal request scheme + `Host` (default ports filled); else 403 |
| Both absent, GET/HEAD/OPTIONS | pass |
| Both absent, other methods | pass only with a marker: `Content-Type: application/json` (or `application/*+json`), `X-Requested-With`, or `X-DLabsOS-Request`; else 403 |

- Method = real method **and** `_method`. 403s use `ApiMessage` (`http.cross_site_rejected`, `http.request_marker_required`). The guard reads neither `APP_URL` nor a host list. The marker row is the path for clients with no `Origin` (curl, scripts), not a preflight forcer.
- Install **at prefix-group level, including GET** (Laravel's default CORS for `api/*` is `*`; core overrides via `config/cors.php` `allowed_origins: []`, but that does not stop form POSTs) and **before `SubstituteBindings`**.
- **GET routes must be side-effect free** (GET without `Origin` passes): mark-read, stamping, `git fetch`, billable calls must be POST/PUT.
- **Token routes** (agent, daemon, MCP) go in a separate group without the guard; the gate must be middleware whose class name ends in `Token` (e.g. `VerifyAgentToken`).
- `tests/Feature/Http/BrowserOriginCoverageTest.php` fails any registered `api/*` route without `browser.origin`, except routes with middleware ending in `Token` outside `Illuminate\` (so `VerifyCsrfToken` does not exempt).

```bash
curl -X POST http://localhost:5758/api/plugins/{slug}/... -H 'Content-Type: application/json' -d '{"name":"x"}'
curl -X DELETE http://localhost:5758/api/plugins/{slug}/... -H 'X-DLabsOS-Request: 1'
```

## Trap: legacy component method called from `$effect` freezes the tab

A not-yet-runes child (`export let`, `$:`) still compiles to signals, so `let timer = null` inside it is reactive. If a runes parent calls its method in `$effect` (`bind:this` + `panel.start()`), the effect subscribes to state the method writes, cancels itself, and loops. No `effect_update_depth_exceeded` when iterations `await`; console stays clean and the main thread dies until the tab is killed. It passes on small data. Fix: `untrack(() => panel.start())` (`import { untrack } from 'svelte'`); same for `$:` calling a function that reads then writes the same state (real case: DMigrasi root component). Diagnose with CDP `Debugger.pause` (`Profiler.stop`/`Runtime.evaluate` hang on the frozen thread). See [`80-svelte-legacy-reactivity.md`](80-svelte-legacy-reactivity.md).

## Pack / install / uninstall

| Command | Effect |
|---|---|
| `php artisan plugin:pack {slug}` | Zip `plugins/{Name}` as is (`storage/app/plugin-exports/{slug}.zip`); drops `.git`, `node_modules`, `.DS_Store`. |
| `php artisan plugin:install {zip} [--force]` | Extract to the same location; target still needs `npm run build` and `php artisan migrate` (printed after install). |
| `php artisan plugin:uninstall {slug} [--force] [--purge]` | Delete the folder; default keeps tables (warning), `--purge` drops them. **Refuses folders with unpushed git work** (`app/Support/PackageRepoGuard.php`); `--discard-repo` overrides. |

Logic: `app/Support/PluginPackager.php` (shared with widget commands). Each installation is a separate deployment: a manually sent zip suffices, no central marketplace.

- **Import validation:** the target folder is strictly validated against the slug and the `protected` flag against the installed package, closing path traversal (`../../app`) and overwrite of protected packages by a crafted zip.
- **Legacy zip shape** (`backend/{Name}/` + `frontend/` + single `daemon/`) is still accepted and flattened on import; generated `.dlpkg` archives carry prebuilt `frontend/dist/` bundles ([D14](../../10-planning/50-rust-desktop/70-decisions-and-risks.md#decisions)) and `server/backend.wasm`. Kernel < 1.2.0 cannot read the new shape.
- In Rust core, `PackageInstaller::pack` and `PackageArchive::open` require prebuilt `frontend/dist/` inside non-headless archives that carry frontend sources, so installed windows render immediately via `/api/{plugins|widgets}/{slug}/frontend/dist/main.js` without a Vite build step.

## One repo per package

Each custom package has its own repo in org `dlabs-os`; repo contents = installed folder = `.zip`, so a package is released, installed, and updated independently of core. Built-in packages (`"protected": true`) live in `dlabs-os/core`.

| Machine | How the package lands |
|---|---|
| Developer | `git clone git@git.dlabs.id:dlabs-os/{Name}.git plugins/{Name}` (the folder **is** the clone). Core `.gitignore`s `plugins/*` except built-ins. |
| User | `plugin:pack` → `.zip` → `plugin:install`. |

Repo name **must** equal the folder name (StudlyCase): `PluginManager::serviceProviderClasses()` derives namespace `App\Plugins\{folder basename}\...`; a mismatch breaks PSR-4 autoload silently.

## Protected packages (`"protected": true`)

A manifest (plugin or widget) with `"protected": true` **cannot be uninstalled**: `plugin:uninstall`/`widget:uninstall` stop before touching migrations/files, and `--force` only skips confirmation. The rule lives in `app/Support/ProtectedPackage.php`, which also derives `removable` in `DSystemInventory` (DSystem UI + MCP `UninstallTool` refuse too). This flag is the **single** statement of what is built in (no hardcoded PHP list): flagged packages ship with core. Currently: `DMarket`, `DSystem`, `DChat`, `DCalendar`, widgets `AiChat`/`Greeting`/`Metrics`/`DCalendar` (`dcalendar-today`). Goods verticals, wallet, signing tools, and office-operation plugins are **not**.

## Headless packages (`"headless": true`)

Provider, commands, and migrations but **no window**, so background tools get the package lifecycle without an empty dock icon. `PluginManager::all()` skips them; `serviceProviderClasses()` still loads them (e.g. `DMarketIssuance`, `DWalletIssuance`). A headless package may have `frontend/` to contribute cards/actions to other packages' UI; `pluginLoader.js` reads its manifest at build time.

## Manifest field `category` (optional)

`{ "slug": "example", "icon": "code", "category": "development" }`: groups apps in Launchpad only. Values: `productivity`, `development`, `communication`, `marketplace`, `system`, `other` (source: `CATEGORIES` in `resources/js/kernel/lib/launchpad.js`). Missing/unknown → **Other**, never an error. `PluginManager::all()` passes it through to `GET /api/plugins` unvalidated.

## Manifest field `license` (optional, informational only)

```json
{ "slug": "example", "license": { "product_id": "plugin:example", "required": true, "trial": { "days": 14 } } }
```

Marks a plugin as paid ([`60-licensing/`](../60-licensing/README.md)); without it the plugin is free. `PluginManager::all()` passes it through. **Frontend gating applies:** `Window.svelte::gateOrNull()` calls `license.require(product_id)` and mounts `kernel/desktop/LicenseGate.svelte` if inactive; there is also a core gate (`CORE_PRODUCT_ID` + `kernel/license/restrictedShell.js`, `core_gate` currently `false`). Backend routes use middleware `RequireLicense` (alias `license`) manually in `routes.php`.

## Rejected alternatives

- Package monorepo — blurs individual versioning.
- Dev symlinks — unstable with the Vite bundler.
- Secondary root scanning.
