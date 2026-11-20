---
name: plugin-engineer
description: Create a new plugin/window for the DLabsOS personal workspace (route /) as one self-contained folder (plugins/{Name}: Laravel backend + Svelte frontend + daemon). Use whenever the user asks to build a new app/plugin/window/panel for the workspace, mentions a backlog idea (task dashboard, calendar, mini-GnuCash, etc.), or wants a new "app" in the dock/desktop, even if they never say "plugin" and only say "I want feature X that opens as a window".
---

# Plugin Engineer: DLabsOS workspace

Every new workspace plugin is a **self-contained module** (Laravel backend + Svelte frontend) that does not touch core code, so it can be exported/imported to other installs (see the end). Architecture rationale: [`docs/00-reference/50-workspace/README.md`](../../../docs/00-reference/50-workspace/README.md); this file covers *how*.

## Required structure

One plugin = one folder; its contents equal its `.zip`.

```
plugins/{Name}/                          # PascalCase, e.g. TaskBoard, GnuCashMini
├── manifest.json                        # {slug, name, backend, compat, icon, width, height}
├── README.md                            # package doc, shipped by plugin:pack
├── {Name}ServiceProvider.php            # boot(): $this->loadRoutesFrom(__DIR__.'/routes.php')
├── routes.php                           # Route::prefix('api/plugins/{slug}')->group(...)
├── Http/Controllers/{Name}Controller.php
├── frontend/                            # mount/unmount contract
│   ├── App.svelte
│   └── main.js                          # export mount(container, ctx) & unmount()
└── daemon/{daemonSlug}/                 # optional, when manifest has a "daemon" block
```

Three easily missed manifest fields: `backend` is **required** and equals this folder name (PascalCase); the installer uses it to know which folder to write, and a slug cannot be turned back into a folder name. `compat.min_kernel` is at least `"1.2.0"` (single-folder package shape). `slug` is kebab-case, used by `apiBase` and `storage/daemons/{slug}`.

PHP sits **flat at the package root**, not in a subfolder: PSR-4 `App\Plugins\` -> `plugins/`.

**No manual registration.** `PluginManager` (`app/Support/PluginManager.php`) scans `plugins/*/manifest.json` for `/api/plugins` and scans `plugins/*/{Name}ServiceProvider.php` to auto-register providers via `AppServiceProvider::register()`. If the folder name and provider class name do not match exactly (`{Name}` identical in both), auto-discovery fails silently: check this first when a new plugin is missing from the dock.

## Frontend contract (`main.js`)

```js
import { mount, unmount } from 'svelte';
import App from './App.svelte';

let instance;
export function mountPlugin(container, ctx) {
    instance = mount(App, { target: container, props: { ctx } });
}
export function unmountPlugin() {
    if (instance) unmount(instance);
}
export { mountPlugin as mount, unmountPlugin as unmount };
```

`ctx` given to `App.svelte`: `{ windowId, apiBase }`; `apiBase` is already `/api/plugins/{slug}`, never hardcode another base URL.

After adding new files under `plugins/{Name}/frontend/`, **restart `npm run dev`** (or run `npm run build`): the kernel `pluginLoader.js` uses `import.meta.glob` over `plugins/*/manifest.json` + `plugins/*/frontend/main.js`, resolved at build time. Import kernel code from inside a package with the `@dlabsos/kernel/...` alias, not a relative `../../kernel/` path; packages must be movable.

## Styling: use the built-in design system, no custom CSS

For common UI patterns (sidebar, nav item, macOS-Settings-style rows, buttons, badges/tags, status dot/text, status bar) use the `@dlabsos/ui` design system; do not copy CSS from other plugins or build local buttons/badges/status. Details and the 4-layer CSS architecture: [`30-design-system.md`](../../../docs/00-reference/50-workspace/30-design-system.md).

```svelte
import { Sidebar, NavItem, SettingsList, Row, StatusBar, resolveIcon } from '@dlabsos/ui';
// loose atoms (plain classes, theme-aware):
//   layout   .dlabsos-split .dlabsos-content
//   nav/list .dlabsos-nav-item(.is-active/.is-selected) .dlabsos-list .dlabsos-row .dlabsos-row-kv(.dlabsos-row-value)
//   buttons  ALWAYS base .dlabsos-btn + variant: -primary -danger -danger-outline -secondary -ghost -warn -icon -dashed -sm
//   status   .dlabsos-status-dot(.is-running/.is-warn/.is-danger/...) .dlabsos-status-text(.is-running/.is-stopped/...)
//   other    .dlabsos-badge(-accent) .dlabsos-tag .dlabsos-section-title .dlabsos-muted .dlabsos-empty .dlabsos-code
//            .dlabsos-modal-actions .dlabsos-modal-error
```

- Buttons: always combine base `.dlabsos-btn` + variant (`class="dlabsos-btn dlabsos-btn-primary"`); a variant alone is incomplete.
- Legacy helpers (`resolveIcon`/`InfoTooltip`/`draggableDialog`) come through the `@dlabsos/shared` alias; no fragile relative `../../../kernel/components/...` paths.
- Colors always via `--dlabsos-*` tokens (theme-aware light/dark), never hardcoded hex (`#dc2626` -> `var(--dlabsos-danger)`, `#16a34a` -> `var(--dlabsos-green)`, ...).
- Shell chrome classes `.desktop-*` (dock/window/taskbar) are off-limits to plugins/widgets; they belong to the kernel.
- **Per-module override** is legitimate: redefine a token on the plugin container (`.myplugin-root { --dlabsos-blue: #... }`); the cascade limits it to the plugin subtree. Truly distinctive structures (tree, cards, editor) may use local Svelte-scoped styles, still with tokens.
- `@dlabsos/*` are platform peer deps and are NOT packed into the `.zip` (the target host provides them). Cleanest references: `plugins/DSystem/frontend/App.svelte` and `plugins/DWebEnv/frontend/components/WorkspaceSwitcher.svelte`.

## Backend: reuse existing services

Before writing new logic, check whether `app/Services/*` already has it (e.g. DTabula reuses `DatabaseService::connectionFor()` instead of building its own DB connection). Do not duplicate core service logic.

**If the plugin takes input used to build dynamic SQL** (table name, database name, anything that cannot be bound as a parameter), validate strictly with a whitelist regex (`^[A-Za-z0-9_]+$`) before interpolating, as in `DTabulaController`. This is mandatory SQL-injection prevention.

## If the plugin needs its own tables

Put migrations in `plugins/{Name}/database/migrations/` and call `$this->loadMigrationsFrom(__DIR__.'/database/migrations')` in `{Name}ServiceProvider::boot()`. Prefix table names with `{slug}_` to avoid collisions with core tables.

## After the plugin works

1. Verify it really works (open the dock, click, interact) with the **qa-verification-engineer** skill; do not trust code that merely reads correctly.
2. **Write the package README** `plugins/{Name}/README.md` (pattern from other packages, e.g. `plugins/DTabula/README.md`); it is the home of plugin detail and ships with `plugin:pack`. Do NOT add rows to kernel docs (`00-reference/50-workspace/`): those are the platform contract and never enumerate concrete plugins (catalog = filesystem `plugins/*/manifest.json` + package READMEs; see [`docs/00-naming-convention.md`](../../../docs/00-naming-convention.md)). Update the `docs/README.md` index only when adding a new *document*, or delegate to the **docs-engineer** skill.
3. If others will use the plugin, remind them of `php artisan plugin:pack {slug}` / `plugin:install` / `plugin:uninstall` to move/remove it on other installs (logic in `app/Support/PluginPackager.php`).

## Reference examples

- `plugins/DKit/`: the minimal **frontend-only** plugin (just `manifest.json` + `frontend/`, no ServiceProvider/routes/backend). Start here when the plugin needs no backend.
- `plugins/DTabula/`: real example with sidebar/list/detail, pagination, and a core service connection; the most representative pattern for plugins with data and navigation.
