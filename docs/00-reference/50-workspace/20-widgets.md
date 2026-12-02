# Widget System

Widgets are persistent desktop surfaces (rail card, overlay panel, window) auto-mounted at desktop load; plugins are dock apps ([`10-plugins.md`](10-plugins.md)). Daemons: [`21-package-daemons.md`](21-package-daemons.md).

## Package layout

One widget = one folder, identical to its `.zip`.

```
widgets/{Name}/
├── manifest.json                     # { slug, name, backend, icon?, apiBase?, daemon?, surfaces: [...] }
├── README.md                         # ships with widget:pack
├── {Name}ServiceProvider.php         # OPTIONAL — routes/services
├── routes.php · Http/ · Services/ · Jobs/ · Models/ · database/migrations/
├── frontend/main.js                  # REQUIRED: export surfaces + mountSurface(id, container, ctx) + unmountSurface(id)
└── daemon/{daemonSlug}/              # OPTIONAL
```

- `surfaces`: `{ id, kind, order?, title?, width?, height?, grid? }`; `kind` = `rail` (card) · `overlay` (free panel) · `window` (opened via `ctx.openWindow`) · `embed` (mounted inside another package's element; `provides: "assistant"` backs the plugin `ctx.assistant`, so `mountSurface(id, container, ctx)` / `unmountSurface(id, container)` may run once per host element, with `ctx.args = {scope, focus, onTurnEnd}`). `backend` = PascalCase package folder; `apiBase` optional.
- `grid?: { colSpan, rowSpan, minColSpan?, minRowSpan? }` (rail/overlay, default `{1,1}`): default size. `min*` fall back to `colSpan`/`rowSpan`, so a widget without `min*` can only grow; one with `min*` can also shrink. Actual position/size is a runtime preference ([grid](#desktop-widget-grid-rail--overlay)).
- One package may have many surfaces sharing one store (metrics: 3 rail cards + 1 window, one SSE connection).
- The kernel never hard-imports a widget; discovery is by `manifest.json` scan (`widgetLoader.js`). Catalog = filesystem + `widgets/{Name}/README.md`.

## Frontend contract

```js
export const surfaces = [{ id: 'cpu', kind: 'rail', order: 1 }];
export function mountSurface(surfaceId, container, ctx) { /* mount(Component, {target: container, props:{ctx}}) */ }
export function unmountSurface(surfaceId) { /* unmount stored instance */ }
```

`ctx` (`kernel/widgetContext.js`) = `{ args, window, openWindow, openIntent, canOpenIntent, theme, ui, p2p, license, apiBase, t, i18n }`:

| Field | Meaning |
|---|---|
| `args` | Frozen birth args of a `window` surface, `{scope, focus, onTurnEnd}` of an `embed`; `null` on rail/overlay. |
| `window` | Window chrome (`setStatus`, `inspector`, `onArgs`, `close`, `setArgs`, `setTitle`), `window` surfaces only ([chrome](00-desktop-kernel.md#window-chrome-footer--inspector-ctxwindow)). |
| `openWindow(opts)` | Open a window (do not import `windowStore.js`). |
| `openIntent(intent)` / `canOpenIntent(intent)` | Open an `open_intent {slug, args}`, kernel targets included (`core.tasks`), or ask (async) whether it would open; same as the plugin ctx. |
| `theme` | Subscribable `resolvedTheme`; for styling use `var(--dlabsos-*)`. |
| `ui` | `{ confirm, dialog }` ([dialogs](00-desktop-kernel.md#dialogs-and-confirmation-ctxui)). |
| `p2p` | Shared SDK ([`70-p2p/`](70-p2p/README.md)). |
| `license` | `{ status, require, refresh, onChange, openMarket }`; manifest `license.required` gating runs before `mountSurface` ([`60-licensing/`](../60-licensing/README.md)). |
| `apiBase` | From manifest; `null` without backend. |
| `t` / `i18n` | `scopedT(slug)` / `{ locale, availableLocales, setLocale }` ([`90-i18n.md`](90-i18n.md)). |

`WidgetHost.svelte` renders rail/overlay surfaces; `window` surfaces register into `Window.svelte` via `findWindowSurface()`. A rail card that opens a window MUST set `data-window-source` = the window surface id (`WidgetCard sourceId`) so the genie effect targets the card, not the dock.

## Desktop widget grid (rail & overlay)

`rail` + `overlay` surfaces sit on a **24 × 14 virtual grid** over the desktop (`WidgetHost.svelte`, `position:fixed; inset:0; display:grid`). Users drag via a thin strip in the card's top padding (`.grid-slot-drag`, grabber pill on hover), so text and clickable cards are never a drag source; every surface resizes via 8 handles and hides via a close chip at its top-right. Position, size and visibility persist server-side.

- Widgets are fluid via CSS (Fluid Grid + `@container`) following `rowSpan`/`colSpan`, not JS size observation.
- `.grid-slot` STRETCHES to `colSpan × rowSpan`: every widget MUST be `width:100%; height:100%`, so collision detection matches what is visible.
- `Setting` `widget_layout` = `{"slug:id": {"col","row","colSpan","rowSpan","hidden"}}`; stored fields win over manifest defaults (`widgetLayoutStore.js::layoutFor`), and the host resolves the same map for MCP (`crates/dlabs-mcp/src/tools/desktop_context.rs::resolve_widget_layout`).
- Resize for rail and overlay; drag/resize start from the rendered geometry (`positioned`), since a never-moved rail sits at a stacked row `layoutFor` does not know.
- Hide: the close chip sets `hidden: true`; hidden surfaces leave the grid and rails do not reserve their rows. The desktop context menu lists one "Show Widget: …" per hidden surface; a re-shown surface whose slot is taken moves to the nearest free slot.
- Desktop context menu alternates two layout actions by `railsAreStacked()`: "Stack Widgets to the Right" (`stackRailsRight()`: rails flush against the right edge in `order`, keeping sizes; overlays move only when covered) and, once stacked, "Tidy Widgets" (`defaultWidgetLayout()`: a layout holding only the hidden flags, so every surface returns to its spaced default). Hidden flags survive both.
- Anti-overlap: a drag snaps via `findFreeSlot(target, span, others)` (nearest free cell; full grid → overlap allowed). A resize never moves the widget: `clampResizeBox()` keeps the edge opposite the handle fixed and stops the dragged edges before the first neighbour.
- Defaults: rail auto-flows the right column by `order` with a 1-row gap; overlays default to greeting `{8,3}` and panel `{6,8}`, mirrored in `widgetLayoutStore.js` and `resolve_widget_layout`.
- `GET/PUT /api/widget-layout` (`crates/dlabs-http/src/preferences.rs`): `layout` is required and must be an object (an empty map resets); fields `col` 0-23, `row` 0-13, `colSpan` 1-24, `rowSpan` 1-14, `hidden` boolean, each optional and reported as `layout.<key>.<field>`; keys are not whitelisted against manifests; uninstalling a widget drops its entries (`remove_widget_layout_entries`).
- MCP: `widget.get_layout`, `widget.set_position` (`{key,col,row}`, merges), `widget.set_size` (`{key,colSpan,rowSpan}`, merges) ([`50-mcp-tools.md`](50-mcp-tools.md)).
- Store `widgetLayoutStore.js` (server-only, no localStorage): `loadWidgetLayout`, `saveWidgetLayout(key, patch)`, `layoutFor`/`spanFor`/`minSpanFor`/`clampToGrid`/`rectsOverlap`/`findFreeSlot`.

## Backend (optional)

`widgets/WidgetManager.php` scans `widgets/*/{Name}ServiceProvider.php` (registered from `AppServiceProvider::register()`).

| Shape | Manifest |
|---|---|
| Pure frontend | no `"backend"` |
| Thin backend (MCP tools only) | `"backend": "{Name}"` |
| Full backend (route + migration + model) | `"backend": "{Name}"` |

Widget→core dependencies are fine; core has zero dependency on widgets (delete `widgets/{Name}` → core still boots).

### Host widget routes (`dlabs-http` + `dlabs-metrics`)

Native Rust readers back host widgets that probe OS hardware or local CLI credentials directly:

- `GET /api/battery[?refresh=1]` (`crates/dlabs-metrics/src/battery.rs`, `crates/dlabs-http/src/preferences.rs`): reads `ioreg` (macOS), `/sys/class/power_supply` (Linux), or `Win32_Battery` / ACPI WMI via PowerShell (Windows), normalizes watts/health/state/times with a 5 s cache, and returns `present: false` with `error` on failure instead of fabricated numbers.
- `GET /api/ai-usage[?refresh=1]` (`crates/dlabs-metrics/src/ai_usage.rs`, `crates/dlabs-http/src/preferences.rs`): probes installed/enabled CLI providers (`claude`, `codex`, `antigravity`, `opencode`) using read-only credential paths filtered by `pkg:ai-usage:providers` (`settings` table), with a 60 s cache keyed per enabled provider set.

## Manifest `license` (optional)

Same as [plugins](10-plugins.md#manifest-field-license-optional-informational-only). No loader enforcement yet (`widgetLoader.js` reads only `slug/name/surfaces/apiBase`); backend routes may use middleware `RequireLicense` (alias `license`).

## Pack / install / uninstall

| Command | Effect |
|---|---|
| `php artisan widget:pack {slug}` | Zip `widgets/{Name}` (default `storage/app/widget-exports/{slug}.zip`), daemon source included. |
| `php artisan widget:install {zip} [--force]` | Extract, then `daemon:sync`. Backend/daemon optional. |
| `php artisan widget:uninstall {slug} [--force] [--purge]` | Delete folder, then `daemon:sync --purge`. Default keeps DB tables (warns); `--purge` runs `migrate:reset --path=...` (drops tables) before `remove()`. |

Shared logic: `plugins/PluginPackager.php` (`export`, `import(..., requireBackend)`, `remove`).

## Rejected alternatives

- JavaScript runtime computation to adapt widgets to the grid — CSS Fluid Grid and `@container` are used instead.
