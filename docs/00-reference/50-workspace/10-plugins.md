# Plugin System

Plugins are dock apps launched into windows (vs [widgets](20-widgets.md)). No concrete catalog here: catalog = `plugins/*/manifest.json` (also `GET /api/plugins`); detail in `plugins/{Name}/README.md` (ships inside the `.dlpkg`).

## Mount contract

Every `frontend/main.js` **must** export `mount(container, ctx)` and `unmount(container)` (same element as `mount`; multi-window packages keep one instance per container). The kernel loads it from the prebuilt `frontend/dist` the package ships — never a Vite build on the user's machine ([D14](../../10-planning/50-rust-desktop/70-decisions-and-risks.md#decisions)).

| `ctx` field | Meaning |
|---|---|
| `windowId`, `apiBase` | Window id; `/api/plugins/{slug}`. |
| `theme` | `'light'`/`'dark'` at open ([Theme](00-desktop-kernel.md#theme-darklightauto)). |
| `ui` | `{ confirm, dialog, toast, pip }` ([dialogs](00-desktop-kernel.md#dialogs-and-confirmation-ctxui)). |
| `window` | `setStatus`/`clearStatus`, `inspector.*`, `onArgs`, `close`, `setArgs`, `setTitle` ([chrome](00-desktop-kernel.md#window-chrome-footer--inspector-ctxwindow)); plugins draw no status bar/detail panel. |
| `args` | Plain data from the opener, `null` if none. |
| `openWindow(opts)` | Open another plugin's window; plain-data `args` + `instanceKey` for multi-instance. |
| `openIntent(intent)` | Open an `open_intent {slug, args}`: kernel slugs or an installed plugin/widget window slug; `false` when malformed or not installed (`kernel/lib/openIntent.js`, `desktop/intentStore.js`). `canOpenIntent(intent)` answers the same after the plugin list loads. |
| `p2p` | Shared SDK ([`70-p2p/`](70-p2p/README.md)). |
| `license` | `{ status, require, refresh, onChange, openMarket }` ([`60-licensing/`](../60-licensing/README.md)); manifest `license.required` is gated BEFORE `mount()`. |
| `t` / `i18n` | `scopedT(slug)`; `{ locale, availableLocales, setLocale }` ([`90-i18n.md`](90-i18n.md)). |
| `assistant` | `{ available(), mount(el, {scope, focus, onTurnEnd}) }`: the assistant chat of the widget whose `embed` surface `provides: "assistant"`, confined to `scope {provider, ref, label?}`; `focus` rides along each turn without splitting history, `onTurnEnd` runs after each reply. The scope pins to the chat session at its first send; the backend asks `AgentScopeRegistry` for the context block, and member-written text is marked so the chat shows it as peer content. |

### `compat.min_kernel` per feature

The kernel version lives in `dlabs_plugin_host::CURRENT_KERNEL_VERSION`; `PackageArchive::open` refuses a package whose `compat.min_kernel` is newer. A package using a feature declares at least that version, unless it guards the call.

| Kernel | Feature | Guarded call keeps old `min_kernel`? |
|---|---|---|
| 1.2.0 | Flat package layout | every package declares ≥ `"1.2.0"` |
| 1.3.0 | Route alias `browser.origin` | no |
| 1.4.0 | `ctx.window.onArgs(cb)` ([semantics](00-desktop-kernel.md#args-for-an-open-window-ctxwindowonargs)) | yes: `ctx.window.onArgs?.(…)` |
| 1.5.0 | `unmount(container)`, `ctx.window.close()`, `setArgs(args)`, chat card registry ([windows](00-desktop-kernel.md#one-shot-windows-ctxwindowclose-and-unmountcontainer), [cards](00-desktop-kernel.md#chat-card-registry-frontendcardsjs)) | `close?.()` yes; `frontend/cards.js` needs `"1.5.0"` |
| 1.6.0 | `ctx.window.setTitle(title)`; `<Kanban>` slot `footer` | yes: `setTitle?.(…)` |
| 1.7.0 | `ctx.assistant` (embedded assistant chat with a scope) | yes: `ctx.assistant?.available?.()` |

## Package layout

One plugin = **one folder** = its `.dlpkg` = its repo. The backend is a Rust WebAssembly guest on `dlabs-plugin-sdk` ([`05-sdk.md`](05-sdk.md)); core has no dependency on it.

```
plugins/{Name}/
├── manifest.json            # slug, name, version, server.entry, permissions, compat, category, license, frontend.dist
├── README.md                # ships in the archive
├── Cargo.toml               # crate-type = ["cdylib", "rlib"]; [[test]] for parity tests
├── src/                     # guest backend: dlabs_plugin_sdk::package!{ router, extensions, mcp tools, … }
├── server/
│   ├── backend.wasm         # guest build (cargo dlabs build / wasm32-wasip2)
│   └── migrations/          # NNNN_*.sql, applied by the host on load (append-only)
├── frontend/
│   ├── main.js              # mount / unmount
│   ├── dist/                # prebuilt ES module bundle (required)
│   └── lang/{en,id}.json    # optional package catalogs
├── lang/                    # optional backend catalogs (guest i18n)
├── daemon/{daemonSlug}/     # optional sidecar ([21-package-daemons.md](21-package-daemons.md))
├── Tests/                   # optional Rust parity tests
└── docs/                    # optional SRS/docs
```

- Folder name = **PascalCase**; `manifest.slug` is the kebab-case identity used by routes and the store. The installer validates the folder against the slug, so a crafted archive cannot escape the package roots.
- Routes: the guest's router is mounted under `/api/plugins/{slug}`; every browser route passes core middleware `verify_browser_origin` ([`origin.rs`](../../../crates/dlabs-http/src/origin.rs)). Host capabilities (db, kv, files, process, p2p, http, agent mesh) are granted only through manifest `server.permissions` and enforced by the host.
- Domain code belongs to the package; core exposes capabilities and registries instead of importing a package. Uninstalling a package removes its backend, its data directory, and its migrations.
- `system-monitor` is a `kind:'window'` surface of the `metrics` widget, not a dock plugin.

### Browser routes and the origin guard

| Request state | Result |
|---|---|
| `Sec-Fetch-Site: same-origin` / `none` | pass |
| `Sec-Fetch-Site` other value | 403 |
| `Sec-Fetch-Site` absent, `Origin: null` | 403 for state-changing methods; GET/HEAD/OPTIONS pass |
| `Sec-Fetch-Site` absent, `Origin` present | pass only if scheme+host+port equal the request `Host`; else 403 |
| Both absent, GET/HEAD/OPTIONS | pass |
| Both absent, other methods | pass only with `Content-Type: application/json`, `X-Requested-With`, or `X-DLabsOS-Request` |

- Method = the real method **and** `_method`. 403s answer `http.cross_site_rejected` / `http.request_marker_required`.
- **GET routes must be side-effect free** (GET without `Origin` passes): mark-read, stamping, `git fetch`, billable calls must be POST/PUT.
- Daemon and agent routes authenticate with their own token (`agents.mesh`, daemon tokens) instead of the browser guard.

## Pack / install / uninstall

| Command | Effect |
|---|---|
| `cargo dlabs pack` (in the package) | Build `server/backend.wasm` when missing, then write `{slug}-{version}.dlpkg`. |
| `dlabs-server package pack <dir> --out <dir>` | Same from core; builds a missing `frontend/dist` first. |
| `dlabs-server package install <archive> [--consent] [--force] [--workspace <path>]` | Verify the archive, check `compat.min_kernel`, ask for consent on new or elevated permissions, install into the workspace, load the backend, apply migrations. |
| `dlabs-server package uninstall <slug> [--purge] [--force]` | Remove the package; `--purge` also drops its data directory. Protected packages are refused. |

- **Import validation:** target folder strictly validated against the slug, permissions compared against the installed package, and protected packages cannot be overwritten.
- `.dlpkg` archives carry `server/backend.wasm` and a prebuilt `frontend/dist/` ([D14](../../10-planning/50-rust-desktop/70-decisions-and-risks.md#decisions)); an archive with frontend sources but no `dist` is rejected at pack and install.
- In a raw checkout only default (`"protected": true`) packages load; others need an explicit install or `DLABS_ENABLE_PACKAGES` ([`10-structure.md`](../10-structure.md)).

## One repo per package

Each custom package has its own repo; repo contents = installed folder = `.dlpkg`, so a package is released, installed, and updated independently of core. Built-in packages (`"protected": true`) live in the core repo.

| Machine | How the package lands |
|---|---|
| Developer | `git clone` the package repo into `plugins/{Name}` (the folder **is** the clone); core `.gitignore`s `plugins/*` except built-ins. |
| User | Pack → `.dlpkg` → `dlabs-server package install` or DSystem → Install Package. |

Repo name **must** equal the folder name.

## Protected packages (`"protected": true`)

A manifest (plugin or widget) with `"protected": true` **cannot be uninstalled**; DSystem refuses too (`removable` in the inventory, `UninstallTool`). The flag is the single statement of what ships with core, and in a checkout it is also the default load set. Currently: `DMarket`, `DSystem`, `DChat`, `DCalendar`, `DNotify`, widgets `AiChat`/`Greeting`/`Metrics`/`DCalendar` (`dcalendar-today`)/`NotifyBell`.

## Headless packages (`"headless": true`)

Backend, migrations, and capabilities but **no window**, so background tools get the package lifecycle without an empty dock icon. `GET /api/plugins` skips them; the host still loads their backend. A headless package may ship a `frontend/` to contribute cards or actions to other packages' UI.

## Manifest field `category` (optional)

`{ "slug": "example", "icon": "code", "category": "development" }` groups apps in Launchpad only. Values: `productivity`, `development`, `communication`, `marketplace`, `system`, `other` (source: `CATEGORIES` in `resources/js/kernel/lib/launchpad.js`). Missing/unknown → **Other**.

## Manifest field `role` (optional, built-in packages only)

`{ "slug": "example", "protected": true, "role": "system-settings" }`: lets the kernel reach a package by what it does instead of its slug. The kernel honours a role only on a `protected` manifest. `system-settings` decides the icon pinned below the dock divider, which is excluded from reorder and hide (the server rejects hiding it). When several protected packages declare it, the lowest slug wins on both client and server. `GET /api/plugins` reports `protected` as true only for in-tree bundle packages; an external package is always `false`.

## Manifest field `license` (optional)

```json
{ "slug": "example", "license": { "product_id": "plugin:example", "required": true, "trial": { "days": 14 } } }
```

Marks a plugin as paid ([`60-licensing/`](../60-licensing/README.md)); without it the plugin is free. **Frontend gating applies:** `Window.svelte::gateOrNull()` calls `license.require(product_id)` and mounts `LicenseGate.svelte` when inactive. Package routes that must stay closed to unlicensed nodes check the license through the host capability.

## Trap: legacy component method called from `$effect` freezes the tab

A not-yet-runes child (`export let`, `$:`) still compiles to signals, so `let timer = null` inside it is reactive. If a runes parent calls its method in `$effect` (`bind:this` + `panel.start()`), the effect subscribes to state the method writes, cancels itself, and loops. No `effect_update_depth_exceeded` when iterations `await`; console stays clean and the main thread dies until the tab is killed. It passes on small data. Fix: `untrack(() => panel.start())`; same for `$:` calling a function that reads then writes the same state. See [`80-svelte-legacy-reactivity.md`](80-svelte-legacy-reactivity.md).

## Rejected alternatives

- Package monorepo — blurs individual versioning.
- Dev symlinks — unstable with the Vite bundler.
- Secondary root scanning.
