# Desktop Kernel (Window Manager)

Core shell: window manager, theme, window chrome, `ctx.ui`, card registry, boot payload, CSRF/logging rules. Dock/icons/Launchpad: [`01-dock-launchpad-icons.md`](01-dock-launchpad-icons.md).

## Kernel code layout

- `resources/js/kernel/desktop/` — shell (window manager, dock, dialogs, theme, background, `widgetLoader.js`/`WidgetHost.svelte`/`widgetContext.js`). Vite entry `kernel/desktop/main.js`. The kernel never imports concrete widgets.
- `resources/js/kernel/components/` — shared UI library (`InfoTooltip`, `draggableDialog`, `icons`, `components/ui/`: [`30-design-system.md`](30-design-system.md)).
- `resources/js/kernel/lib/` — plain JS helpers (`createPluginContext.js`, `dmarketStatus.js`, `markdown.js`, `diagram.js`, `formKeys.js`, `log.js`, `sidebarWidth.js`), imported **relatively**, not via alias. Tested in `kernel/lib/__tests__/` (`npm run test:js`; cross-kernel guards in `resources/js/__tests__/`): put guarded rules here, not inside `.svelte`.
- `markdown.js` (`safeRenderer`) **must** be used by every panel embedding markdown via `{@html}` (`marked.use()` mutates a singleton; a private policy overwrites everyone's). Fenced `mermaid`/`dbml` become `<div data-dlabsos-diagram="{kind}" data-source="{encodeURIComponent}">` around the plain code block; panels call `hydrateDiagrams(rootEl)` after `{@html}` changes and the returned disposer before replacing content ([`33-diagram.md`](33-diagram.md)).
- `import.meta.glob` resolves at **build time**: new plugin/widget needs `npm run build`.

Selective table (files with decisions/gotchas); full list: `ls resources/js/kernel/desktop/`.

| File | Role |
|---|---|
| `kernel/desktop/windowStore.js` | All window state; persists to `localStorage` (`workspace.windows.v1`, anti-flash) and server (`Setting window_layout`, `GET`/`PUT /api/window-layout`, source of truth). `openWindow({pluginSlug,title,width,height,args?,instanceKey?})`: `args` reach `ctx.args` and persist; if the window is already open, passed `args` (`null` yes, `undefined` no) **replace** stored args and go to `onArgs`; `instanceKey` relaxes 1-window-per-slug (e.g. `project-{id}`). Window `id` is a **stable UUID** (`crypto.randomUUID()`, sent as `windowUid`), never derived from array position (keyed-each would reuse the wrong `Window`). Realtime cross-tab sync via Reverb (public channel `window-layout`, event `WindowLayoutUpdated` from `WindowLayoutController::update()`); each PUT carries `originId` so the sender ignores its echo; incoming broadcasts are deferred while `gestureActive` (drag/resize). |
| `kernel/desktop/displayModeStore.js` | Display mode (`Setting desktop_display_mode`, `GET`/`PUT /api/desktop-preferences/display-mode`, set in DSystem → Displays): `mirror` (default, every tab shows all windows) or `extend` (each tab is its own desktop). See [Displays](#displays-mirror--extend). |
| `kernel/desktop/windowGeometry.js` | Pure position rules (tested). `clampPosition(win, vw, vh)`: `x ∈ [96 − width, vw − 96]` (`MIN_VISIBLE`), `y ∈ [0, vh − 40]` (`TITLEBAR_GRIP`), so the titlebar stays reachable. Used by drag, hydrate/Reverb, browser resize, `resizeWindowFromEdge` (only the top edge bounded `y ≥ 0`). New windows (`openWindow`, cascade and child) use strict `clampInside`; `fitToViewport(win, clamp)` takes the clamp (default loose). |
| `kernel/desktop/pluginLoader.js` | `import.meta.glob('../../plugins/*/main.js')`: one lazy chunk per plugin; also reads `frontend/` of headless packages. |
| `kernel/desktop/pluginRegistry.js` | Cached plugin manifests (`load()` idempotent fetch of `/api/plugins`, `getManifest(slug)` sync); used by `Desktop.svelte` and `Window.svelte` (license gating needs manifest `license`). |
| `kernel/lib/cardRegistry.js` | [Card registry](#chat-card-registry-frontendcardsjs); pure logic in `cardRegistryCore.js`. |
| `kernel/lib/callWindow.js` | `isCallHandlerWindow(w, slug)`: only DChat's **main** window (no `instanceKey`) answers calls in `p2pCallNotify.js`; counting share/peer-map windows would lose incoming offers silently. |
| `kernel/desktop/p2pNotify.js` | OS notification + tone for incoming DChat messages while the tab lives, DChat window open or not. Listens to mailbox `msg`/`gmsg` and doc `change` `msg:` keys (deduped by `topic:author:ts`). Notifies unless the user is reading that conversation (tab visible + focused, DChat main window topmost, same topic): DChat in front on another conversation = tone only. Permission and audio unlock on the first `pointerdown`, or from DChat Settings. Rules and the DChat contract (localStorage directory/prefs/lock keys) are pure in `kernel/lib/chatNotify.js` (tested); tone in `kernel/lib/notifySound.js`. Needs one open DLabsOS tab: no notification once every tab is closed. |
| `kernel/desktop/widgetLoader.js` | `import.meta.glob('../../widgets/*/manifest.json', {eager})` + `../../widgets/*/main.js` (lazy); `listWidgetSurfaces()`, `findWindowSurface(key)`, `loadWidget(slug)` ([`20-widgets.md`](20-widgets.md)). |
| `kernel/desktop/WidgetHost.svelte` | Renders `rail`/`overlay` surfaces via each package's `mountSurface()`. |
| `kernel/desktop/widgetContext.js` | `buildWidgetCtx()` assembles widget `ctx`. |
| `kernel/desktop/Window.svelte` | Window frame (traffic lights, drag titlebar, resize); mounts a widget window surface (`findWindowSurface` → `mountSurface`) or a plugin (`pluginLoader.js`); assembles the `ctx` for both. **License gating:** before mount, checks manifest `license.required` (plugin via `pluginRegistry`, widget via `listWidgetSurfaces()`); inactive → mounts `LicenseGate.svelte` ([`60-licensing/`](../60-licensing/README.md)). |
| `kernel/desktop/Desktop.svelte` | Dock + taskbar + all windows + `Background` + `WidgetHost`. |
| `kernel/desktop/Launchpad.svelte` | [Launchpad](01-dock-launchpad-icons.md); logic in `kernel/lib/launchpad.js`. |
| `kernel/lib/placement.js` | `placeAtPoint()` for layers at the cursor (context menu): flips near an edge, clamps if the flip does not fit, sets `maxHeight`. `clampToBounds()` for **dragged** boxes (`FloatingPanel`, `PipHost`): clamp only, **no** flip. Element-anchored layers stay bits-ui (floating-ui). Tested. |
| `kernel/desktop/Background.svelte` | Hotlinked Unsplash photo (`images.unsplash.com`) with Ken Burns (50 s), pastel tint, blurred gradient blobs, mouse parallax (rAF-throttled); off under `prefers-reduced-motion`; offline fallback = static CSS gradient on `.desktop-background`. |

## Displays (mirror / extend)

Like a laptop on a projector. In `extend` mode each browser tab is a separate desktop (`Desktop 1, 2, …`, shown in the tab title) with its own windows; wallpaper, widgets, dock and desktop icons stay shared.

- **Which desktop a tab is**: decided by the server so tabs that cannot see each other (another browser, a private window, another device) still differ. Each extend-mode tab heartbeats `POST /api/displays/heartbeat` (`tabId` per page load, the desktop it holds, its remembered desktop from `sessionStorage workspace.display.v1`) every 20 s; `DisplayRegistry` (in-memory claims under a mutex) keeps a held desktop, gives a duplicated tab a new one (the older holder wins), else the remembered one when free, else the lowest free number. `pagehide` sends `POST /api/displays/release` (beacon) so a reload gets its number back; a tab that just stops is dropped after 150 s. The reply also carries the mode, so tabs elsewhere follow a switch within one beat (same-browser tabs at once via `BroadcastChannel('dlabsos-displays')`). While settling (`PENDING_DISPLAY`) the tab shows no windows and saves nothing.
- **Storage**: one `window_layout`; every window carries `display` (missing = `1`, so older layouts land on Desktop 1). An extend-mode `PUT` sends `display`, and `merge_display()` replaces only that desktop's windows, keeping the other tabs'. The active full-screen space is kept per desktop in `activeSpaces`; `activeSpace` mirrors Desktop 1. Without `display` (mirror) the layout is replaced whole, as before.
- **Client**: `windowStore` holds only this tab's windows (filtered in `applyServerState`), so dedup, focus and the dock work per desktop unchanged; the anti-flash cache is per desktop (`workspace.windows.v1:{n}`). Switching mode or desktop reloads the window set.
- Not yet: sending a window to another desktop.

## Boot payload (`window.__DLABS_BOOT__`)

`DesktopController` injects dynamic frontend runtime config (e.g. `onboarded`, `lockEnabled`, `locale`, Reverb settings) as `window.__DLABS_BOOT__`, **not** baked via `import.meta.env.VITE_*`: one compiled release artifact must serve installs with different WebSocket/Reverb credentials and hosts. Lock/onboarding fields: [`60-lock-onboarding.md`](60-lock-onboarding.md).

## Theme (dark/light/auto)

`kernel/desktop/themeStore.js`: `theme` (writable `'light'|'dark'|'auto'`, `localStorage` `workspace.theme.v1`) and `resolvedTheme` (derived; `auto` follows `prefers-color-scheme`). `resolvedTheme` writes `document.body.dataset.theme`; all dark/light styling keys off it.

Palette = CSS custom properties `--dlabsos-*` on `body` (light) and `body[data-theme='dark']` (`resources/css/app.css`), sampled from the logo (blue `#2088C3`, green `#5CD313`). Chrome classes use `.desktop-*`. Layers/overrides: [CSS architecture](30-design-system.md#css-architecture-core--desktop--plugin--widget).

Plugins inherit variables via the DOM cascade: use `var(--dlabsos-text)` etc. For reactive JS import `resolvedTheme` from `../../kernel/desktop/themeStore.js`; `ctx.theme` is a one-time snapshot. Toggle: desktop context menu → "Change Theme…" (`ThemeDialog.svelte`, Light/Dark/Auto cards). Locale persistence: `kernel/desktop/localeStore.js` ([`90-i18n.md`](90-i18n.md)). Skins: [`40-skins.md`](40-skins.md).

## Window chrome (footer + inspector, `ctx.window`)

Plugins do **not** draw their own status bar or detail panel. `WindowChrome.svelte` renders them; state in `kernel/desktop/windowChromeStore.js` (keyed by `windowId`); exposed through `ctx.window`.

```
.dlabsos-window                (flex column)
├─ .dlabsos-window-titlebar
├─ .dlabsos-window-main        (flex ROW)
│  ├─ .desktop-window-body     (flex:1 — plugin mount point)
│  └─ .dlabsos-window-inspector (right panel)
└─ .dlabsos-window-footer      (only when there is content)
```

Footer and inspector are **flex children**: the body shrinks, so the last content row is never covered (no `padding-bottom` patches).

### Footer

```js
ctx.window.setStatus({
  state: 'idle' | 'running' | 'done' | 'failed',   // colors the row
  left:  ['12 online', { text: '11 unknown', tone: 'warn' }],
  right: [{ text: 'Scanned 5 hours ago', tone: 'dim' }],
});
ctx.window.clearStatus();   // footer disappears entirely
```

- Items are **plain data** `{ text, tone?, icon?, title?, onClick?, spinner? }`; a string = `{ text }`. `tone`: `dim|muted|warn|danger|success`. `icon` by **name** via `kernel/components/icons.js`. `onClick` renders a button.
- Call `setStatus()` again on every change, **only from reactive blocks** (`$:`/`$effect`), not `setTimeout`/raw `await` continuations (they can write status for a closed window and resurrect its chrome entry).
- Items with no `text`, `icon`, or `spinner` are **dropped** (covers `0 && {…}` and `'' && {…}`). Inputs/clickable controls belong in a `<Toolbar>`, not the footer.

### Inspector (right panel)

```js
const el = ctx.window.inspector.open({ title: '192.168.100.12', width: 340 });
instance = mount(HostDetail, { target: el, props: { … } });   // Svelte 5 mount()

ctx.window.inspector.setTitle('192.168.100.45');
ctx.window.inspector.onClose(fn);   // user pressed X (kernel)
ctx.window.inspector.close();       // programmatic — does NOT fire onClose
```

The kernel draws header (title, collapse, close), left-edge drag handle, and collapsed state; the plugin fills the body. The returned element has the body's full height, so a plugin can lay out with `height: 100%` and its own scroller (a chat that keeps its input at the bottom); content taller than that still scrolls in the inspector body.

- `open()` returns the element **immediately**; it is **idempotent**, but the plugin must `unmount()` its old instance **before** calling it again.
- The mounted component lives outside the plugin tree: `unmount()` in `onDestroy`.
- Props that change while open go through a **store** passed once (plain props are a mount snapshot; remount discards typed form input).
- The panel is not plugin markup, so it does **not** disappear when its branch dies: write the show condition explicitly (see `dnetadmin/App.svelte` `syncInspector(...)`).
- Collapsed state resets each time the panel opens from closed.

### Persistence

Inspector width/collapse are stored **per window** in field `chrome` of the window record, via `saveWindowLayout()`. `WindowLayoutController` **must** register rule `windows.*.chrome` (`validate()` drops undeclared fields silently). `saveWindowLayout()` is **serialized** (`kernel/lib/serialSave.js`): one PUT in flight, later calls coalesce into one follow-up; parallel PUTs can commit out of order and resurrect a closed window. Width clamped 240–640 px; double-click handle = default; `open({ width })` is only a suggestion (ignored if the user dragged). Widget `kind:'window'` surfaces get the same `ctx.window` via `buildWidgetCtx({ windowId })`; rail/overlay get `null`.

### Args for an open window (`ctx.window.onArgs`)

Since kernel 1.4.0. `openWindow()` dedups per `pluginSlug`+`instanceKey`; for an existing window the call's args are handed to it:

```js
const off = ctx.window.onArgs?.((args) => openFrom(args));   // `?.`: kernel < 1.4.0
```

- Only for an already-live window; birth args come from `ctx.args`.
- **Replace, not merge**; persisted, so reload mounts with the latest args. A package applying args once must remember what it applied.
- No dedup: identical args arrive twice. `undefined` (dock click) does nothing; `null` is delivered.
- **Frozen copy**: `structuredClone` (JSON fallback; functions dropped). Only plain objects/arrays accepted; others rejected with `console.warn` (window still opens, old args stay, new window gets `args: null`). Restored layouts are filtered the same way.
- Only in the tab that called `openWindow`; other tabs get the record via `window_layout` sync, no callback. Listener exceptions are logged (`safeCall`). Registry: `kernel/lib/windowArgs.js`.

### One-shot windows (`ctx.window.close()` and `unmount(container)`)

Since kernel 1.5.0.

```js
ctx.window.close?.();         // `?.`: kernel < 1.5.0
ctx.window.setArgs?.(args);   // replace stored args; `false` if rejected
```

- `close()` = `closeWindow(windowId)` (same as the close button): record and args leave the layout, `onArgs` listeners drop, package `unmount` runs, chrome is discarded. For windows whose args must not re-mount after reload (e.g. DChat `share`).
- `setArgs(args)` replaces the record's `args` and saves, **without** focus/restore and **without** `onArgs`; same copy rules as `openWindow()`. Use it to drop a handled one-shot request.
- Widget `kind:'window'` surfaces get both via `chromeFor`.
- `Window.svelte` calls `unmount(container)` with the element given to `mount(container, ctx)`. Multi-window packages (`instanceKey`) must keep instances **per container**.
- Guarded by `resources/js/__tests__/window-lifecycle.test.js`.

### Window title (`ctx.window.setTitle`)

Since kernel 1.6.0: `ctx.window.setTitle?.(project.name)`. The title comes from `openWindow({ title })`; reopening does **not** change it. `setTitle` updates the record and saves (titlebar, taskbar, other tabs, reload follow; no focus). Sanitized by `kernel/lib/windowTitle.js` (`cleanWindowTitle`: spaces collapsed, max 200 chars; empty/non-string → `false`; identical title → no save).

## Chat card registry (`frontend/cards.js`)

Since kernel 1.5.0. Packages contribute card kinds renderable in chat (DChat) without the renderer knowing them. `kernel/lib/cardRegistry.js` lazy-globs `plugins/*/frontend/cards.js` (isolated per package, each under its own `try/catch`) and loads all at `ready()`. It is not loaded at boot; it rides in the DChat chunk. A `cards.js` is only a descriptor map: no top-level side effects, no static component imports.

```js
// frontend/cards.js of package dspec
export default {
    'dspec.doc': { label: 'card.doc', load: () => import('./cards/DocCard.svelte') },
};
```

- **Kind** matches `/^[a-z0-9-]{1,64}\.[a-z0-9-]{1,64}$/` and its prefix **must be the owner's manifest slug**. Rejected with `console.warn`: foreign prefix, descriptor without string `label`/function `load`, `cards.js` without manifest, slugs claimed by several folders. Only exception: legacy `dnode.package-offer` owned by `dchat`.
- `label` = i18n key in the owner's namespace; `load()` runs lazily and the component must export `default`.
- API: `ready()`; `kinds()`; `ownerOf(kind)`; `resolve(kind)` → `{slug,label,load}` or `null` (unregistered **or** owner absent from `pluginRegistry.getManifest()`; headless packages never appear there); `ensureOwnerCatalog(kind)`; `ownerLicenseBlocked(kind)`; `labelFor(kind)`; `rendererProps(kind, {ref, peer})`.
- **License gate:** the renderer must not mount a card whose `ownerLicenseBlocked(kind)` is `true`. The card path only reads `license.status()` and **never starts a trial** (`license.require()` is for `Window.svelte`). Untouched trial = locked; DChat shows a "license needed" stub opening the owner's window.
- **Renderer props** `{kind, ref, peer, t, apiBase}` with `t = scopedT(owner slug)`, `apiBase = /api/plugins/{owner slug}`. Only the pointer `{kind, ref}` travels in the message; content comes from the owner's local backend.
- **`peer` is a claim, not verified identity** (written by the peer in the CRDT): display/lookup hint only, never authorization.
- Unresolved kinds render as a stub ("Card from package {slug} (not installed)"); load/render failures are caught by `<svelte:boundary>` → "failed to load" stub.

## Dialogs and confirmation (`ctx.ui`)

Plugins/widgets build **no** overlay/dialog of their own. `DialogHost.svelte` (rendered once by `Desktop.svelte`) owns position, drag (`draggableDialog.js`), z-order, Escape/Enter, theme, and cleanup (a window's dialogs close with it). Call `ctx.ui.confirm(...)`/`ctx.ui.dialog(...)`.

```js
const ok = await ctx.ui.confirm({ message: `Delete table "${name}"?`, confirmWord: name, confirmLabel: 'Delete' });
```

`confirmWord` (optional) gates the button until retyped. Resolves `true` on confirm, `false` on cancel/backdrop/window closed.

**Dialog/form:** the body is a plain `.svelte` (gets injected `close` prop plus own props); core owns the shell (header with `title`/`subtitle`/close button, scrollable content, pinned footer). Full layout contract: [`31-ui-components.md`](31-ui-components.md#dialogs-header-content-footer).

```js
ctx.ui.dialog({
    title: 'Create new table',
    subtitle: 'Optional helper text',
    component: CreateTableFields,
    props: { onSubmit: createTable },
    size: 'md', // 'sm' | 'md' | 'lg' | 'xl' | 'full', or `width` / `wide: true`
});
```

Show errors with `.dlabsos-modal-error`; footer buttons use `<Button variant>` from `@dlabsos/ui`. No `.dlabsos-btn*` class exists; only `.dlabsos-modal-actions` and `.dlabsos-modal-error` are global. Never set `min-width` larger than the modal on the body component (size the modal via `size`/`width`/`wide` instead).

**`chrome: false`** = no title bar/footer from core (backdrop, drag, position, z-index, lifecycle stay); the component renders everything and calls `close()`:

```js
ctx.ui.dialog({ component: NginxManagerBody, props: {...}, chrome: false, wide: true });
```

Size: `width` (CSS value) or `wide: true` (≈34rem). Code: `kernel/desktop/dialogStore.js` (`confirmFor`/`openDialogFor`/`closeDialogsForWindow`), `DialogHost.svelte`.

### Keyboard: a dialog is a `<form>`

The panel is a **`<form>`** (`Modal.svelte` `formShell`; not for `bare`/`chrome:false`, which get Enter via the `Modal.onKeydown` safety net). Do not simulate form semantics:

| Action | Behavior |
|---|---|
| Enter in `<input>`/`<select>` | Clicks the first `type="submit"` button (disabled blocks) |
| Enter in `<textarea>` | Newline |
| Cmd/Ctrl+Enter | Submit from anywhere |
| Escape | Closes (`dismissible: false` disables); `stopPropagation` so Space is not exited; open bits-ui dropdown gets it first |
| Tab / Shift+Tab | Trapped in the panel |
| On open | Focus `[data-autofocus]`, else first field, else submit; `data-autofocus="select"` selects content; focus returns to trigger on close |
| IME active | Enter never submits (`isComposing`) |

- Footer via `actions`: `primary`/`danger` variants become the default button; override with `submit: true|false`. Own footer: `type="submit"` on the main button.
- **Do not** wrap the body in your own `<form>` or write `on:keydown` Enter handlers (double-submits). Native `<button>` must be `type="button"` unless main action (`Button` already is).
- Outside dialogs use `<form on:submit|preventDefault>`. Key predicates come from `kernel/lib/formKeys.js` (`isEnterSubmit`, `isCommandEnter`, `isComposing`, `composerKeydown`, `commitOnEnter`); never rewrite per component.

### Toast (`ctx.ui.toast`)

Global transient notification owned by core; packages build none.

```js
ctx.ui.toast('Saved');
ctx.ui.toast({ message: 'Deploy failed', variant: 'danger', title: 'Error', duration: 0 }); // 0 = sticky
```

`variant`: `info|success|warn|danger`. `kernel/desktop/toastStore.js`, `ToastHost.svelte`.

## Save and load failures & CSRF (`lib/log.js`)

**Plain curl is not proof of a CSRF bug, nor is `Sec-Fetch-Site` a guarantee.** `PreventRequestForgery` (Laravel 13, `bootstrap/app.php`) passes writes with `Sec-Fetch-Site: same-origin`, but browsers send it only to trustworthy origins (`https://…`, `http://localhost`, `http://127.0.0.1`). On `http://server.test:5758` or `http://{LAN IP}:5758` a `web`-group route missing from `except` needs a CSRF token and a plain `fetch` ends in 419.

```bash
curl -X PUT localhost:5758/api/widget-layout -d '{"layout":{}}'                                  # 419
curl -X PUT localhost:5758/api/widget-layout -H 'Sec-Fetch-Site: same-origin' -d '{"layout":{}}'  # as a trustworthy-origin browser
```

- The `except` list is **not** redundant; its replacement is `browser.origin` ([`10-plugins.md`](10-plugins.md#browser-routes-must-use-the-origin-guard), [architecture](../00-architecture.md)) on the whole `api` group of `routes/desktop.php`.
- `PreventRequestForgery::runningUnitTests()` bypasses CSRF under `RefreshDatabase`/Pest: **a green suite proves nothing** here. Test kernel POST/PUT endpoints from a real browser on the host users use (e.g. `http://server.test:5758`).

**Failures must not be silent.** Stores writing/reading server state (`window_layout`, `widget_layout`, `dock_order`, `desktop-preferences/*`, `sidebar_widths`, …) must not use `.catch(() => {})`. Use `kernel/lib/log.js`:

- `warn(scope, message, error)` — `console.warn('[scope] message', error)`.
- `swallow(scope, message)` — returns a function: `.catch(swallow('dockStore', 'failed to save dock order'))`.
- `safeCall(scope, fn, arg)` — wraps listener callbacks (used by `p2p/client.js`, `license/client.js`).

`console.warn` only, no toast. Deliberately silent (with a comment): `localStorage` writes, optional Web APIs (`Notification`, clipboard), response normalization (`r.json().catch(() => ({}))`).

## Styling and background scoping

Class `desktop-body` on `<body>` (`workspace/index.blade.php`) scopes the background: `body.desktop-body { background: none; overflow: hidden; }` (`Background.svelte` paints its own). It only scopes the background; `--dlabsos-*` tokens live on plain `body`. Chrome classes use `.desktop-*`.
