# Upstream sync: desktop kernel UI (S1)

Port the upstream desktop kernel UI work (window anatomy, list panes, resizable widgets, dock, footer, CodeEditor) and the widget layout backend. Rules, ranges and priority: [README](README.md).

### S1.1 Window anatomy: sticky glass PageHeader and createNavHistory
- **Status:** done. Rust `resources/js/kernel/components/ui/layout/PageHeader.svelte` is the old plain header: it has a hand-rolled `<button>` pill and no `position: sticky`, `align`, or `ButtonGroup`. `resources/js/kernel/lib/navHistory.js` does not exist.
- **Upstream:** b02940d (file attribution is [INFERENCE] from content). Key files: `PageHeader.svelte`, `Content.svelte` (adds `.is-scrolled`), `Toolbar.svelte`, `WindowChrome.svelte`, `primitives/ButtonGroup.svelte` (`variant="capsule" separated`), `resources/css/app.css` (`--dlabsos-material-bar-bg`, `--dlabsos-material-bar-filter`, `--dlabsos-band-inset-start`), `lib/navHistory.js`, `components/ui/index.js`.
- **Rust target:** the same paths under `resources/js/kernel/`. No Rust crate changes.
- **Change:**
  - apply clean: `PageHeader.svelte`, `Content.svelte`, `Toolbar.svelte`, `WindowChrome.svelte`, `ButtonGroup.svelte`, `resources/css/app.css`, `components/ui/index.js` (adds `export { createNavHistory } from '../../lib/navHistory.js'`).
  - copy new: `resources/js/kernel/lib/navHistory.js`. `createNavHistory(initial, {same, limit=50})` returns a store `{current, canBack, canForward}` plus `push`, `replace`, `back`, `forward`. Pushing an entry that is shallow-equal to the current one does nothing.
  - The i18n keys `ui.pageHeader.{back,forward,navigation}` already exist in `resources/js/kernel/lang/{en,id}.json`.
  - Prebuilt package frontends pick up the new exports automatically, because `resources/js/kernel/shared/ui.js` is `export * from '../components/ui/index.js'`.
- **Tests to port:** copy `resources/js/kernel/lib/__tests__/navHistory.test.js` as is. It covers push/back/forward, truncating the forward branch, dedupe of equal entries, object entries, `replace`, and `limit`.
- **Depends on:** -
- **Verify:** `node --test resources/js/kernel/lib/__tests__/navHistory.test.js`, then `pnpm build`.

### S1.2 ListPane, ListSection, foldable Sidebar, columnResize
- **Status:** done. `ListPane.svelte`, `ListSection.svelte` and `lib/columnResize.js` are missing in Rust. Rust `Sidebar.svelte:9-12` has no `collapsed` prop.
- **Upstream:** dcb8ed5, a78d41a. Key files: `layout/ListPane.svelte`, `layout/ListSection.svelte`, `layout/Sidebar.svelte` (`collapsed`, `actions` slot, uses `createColumnResize`), `layout/ListItem.svelte` (`tone="neutral"`, `caption`), `primitives/Input.svelte` (pill inside a sidebar), `components/icons.js`, `lib/columnResize.js`.
- **Rust target:** `resources/js/kernel/components/ui/{layout,primitives}/`, `resources/js/kernel/lib/`.
- **Change:**
  - copy new: `ListPane.svelte`, `ListSection.svelte`, `lib/columnResize.js`.
  - apply clean: `Sidebar.svelte`, `ListItem.svelte`, `Input.svelte`, `icons.js`, and `ui/index.js` (the `ListPane`/`ListSection` exports).
  - `PinInput.svelte` and `keyvault/UnlockSignerDialog.svelte` are also in the range and also apply clean. Which commit they belong to is [INFERENCE] (probably this styling pass).
  - Width persistence reuses `lib/sidebarWidth.js`. Rust already exports `getSidebarWidth`, `loadSidebarWidths`, `resetSidebarWidth` and `saveSidebarWidth` there, and serves `PUT /api/sidebar-widths` from `crates/dlabs-http/src/preferences.rs`. A ListPane `key` shares the `sidebar_widths` setting with Sidebar keys. No backend change.
- **Tests to port:** copy `resources/js/kernel/lib/__tests__/columnResize.test.js` (`clampWidth` bounds, `createColumnResize` load/reset).
- **Depends on:** S1.1, because `ui/index.js` is touched by both; apply S1.1 first.
- **Verify:** `node --test resources/js/kernel/lib/__tests__/columnResize.test.js`, then `pnpm build`.

### S1.3 Widget layout backend: validation, hidden flag, default geometry, uninstall cleanup
- **Status:** done.
  - `update_widget_layout` (`crates/dlabs-http/src/preferences.rs:275-295`) only checks that `layout` exists, then stores any value. It does no per-entry validation, does not check the type, and ignores errors from `set_setting`.
  - `resolve_widget_layout` (`crates/dlabs-mcp/src/tools/desktop_context.rs:26-79`) still uses the old rules: rail row is `(order-1)*(rowSpan+1)`, overlays default to greeting (1,0) and panel (7,7), surfaces are not sorted, and there is no `hidden` field.
  - Uninstalling a package does not touch `widget_layout` (`crates/dlabs-plugin-host/src/installer.rs:976-1024`, `crates/dlabs-http/src/packages/mod.rs:446-482`).
- **Upstream:** 50b6bfe. `app/Http/Controllers/Workspace/WidgetLayoutController.php`, `app/Support/WidgetLayout.php` (`resolveAll`, `remove`), `app/Console/Commands/WidgetUninstallCommand.php:83`.
- **Rust target:** `crates/dlabs-http/src/preferences.rs`, `crates/dlabs-mcp/src/tools/desktop_context.rs`, `crates/dlabs-http/src/packages/mod.rs` (`uninstall_package`), `apps/server/src/package_cli.rs:322`.
- **Change:**
  - **Route:** `PUT /api/widget-layout` with body `{layout}`.
    - Missing `layout` → 422 with `errors.layout` (already handled).
    - `layout` must be an object, or an empty array, which means reset (PHP `present|array`). Anything else → 422 `errors.layout`.
    - Each entry, all fields optional: `col` integer 0-23, `row` 0-13, `colSpan` 1-24, `rowSpan` 1-14, `hidden` boolean.
    - Errors use the key `layout.<slug:id>.<field>`.
    - Response is 200 `{layout}` echoing what was stored.
    - Return 500 when `set_setting` fails instead of `let _ =`.
    - `GET` stays `{layout}`, defaulting to `[]`.
  - **resolve_widget_layout, ported from `resolveAll`:**
    - Collect rail and overlay surfaces, then emit rails sorted by `order` (stable, default 0) followed by overlays sorted by `order`.
    - Keep a running `rail_row` that starts at 0.
    - `hidden = saved.hidden === true` (strict).
    - With a saved col/row, use it. Otherwise a rail sits at col `24 - colSpan`, row `rail_row`, and an overlay uses greeting `{8,3}`, panel `{6,8}`, or `{0,0}`.
    - After each rail that is not hidden, add `rowSpan + 1` to `rail_row`, whether or not that rail has a saved position.
    - Output per key: `{col,row,colSpan,rowSpan,title,kind,hidden}`.
  - **Uninstall:** when `report.package_type == "widget"`, drop every `widget_layout` key that starts with `"{slug}:"` (`WidgetLayout::remove`). The Rust copy of `20-widgets.md` already documented this, so the gap predates this range. Fix it here anyway.
  - `dlabs-core/src/support/widget_layout.rs` (`WidgetLayoutManager`) is in-memory, only used by `core_services_test`, and not wired to HTTP. Leave it alone.
- **Tests to port:**
  - `tests/Feature/WidgetLayoutControllerTest.php` → new `crates/dlabs-http/tests/widget_layout_test.rs`, using the DB setup from `core_services_http_test.rs:98-111` (`TestDatabase::create` + `migrate` + `with_db_pool`). Cases: the hidden flag round-trips; `layout: []` resets and `GET` returns `[]`; a missing `layout` gives 422 `errors.layout`; `hidden: "maybe"` gives 422 `errors["layout.metrics:overview.hidden"]`. Add `col: 24` → 422.
  - `tests/Unit/WidgetLayoutTest.php` → `crates/dlabs-mcp/tests/desktop_context_test.rs`, feeding the real `widgets/*/manifest.json` (read from `env!("CARGO_MANIFEST_DIR")/../../widgets`). Cases:
    - `ai-chat:panel` never moved → `{6,8,<manifest spans>,"Panel","overlay",false}`.
    - Saved `metrics:overview {17,1}` merges with the manifest spans.
    - `hidden` is reported and the position is kept.
    - `dcalendar-today:today` row 0; `metrics:overview` row = calendar rowSpan + 1 and col = 24 - colSpan. With the calendar hidden, metrics moves to row 0.
    - `metrics:system-monitor` (a window surface) is excluded.
  - Update the existing assertions at `desktop_context_test.rs:26-27`: add `"hidden": false`, and `metrics:cpu` row 3 becomes row 0 under cumulative stacking.
- **Depends on:** S1.5, because the manifest spans feed the real-manifest test.
- **Verify:** `cargo test -p dlabs-http --test widget_layout_test`, `cargo test -p dlabs-mcp --test desktop_context_test`, `cargo test -p dlabs-http --test packages_test`.

### S1.4 Widget grid UI: resize every surface, hide/show, resize never moves a widget
- **Status:** done. The Rust `WidgetHost.svelte` only resizes overlays (`{#if s.kind === 'overlay'}`), uses `resolveResizeCollision` (shrink, then `findFreeSlot`, so the widget moves), and has no close chip or hidden filter. `widgetLayoutStore.js` has no `setWidgetHidden`, `isWidgetHidden` or `clampResizeBox`.
- **Upstream:** 50b6bfe, 25ae666. Files: `desktop/WidgetHost.svelte`, `desktop/widgetLayoutStore.js`, `desktop/Desktop.svelte` (`hiddenWidgets`), `desktop/ContextMenu.svelte`, `kernel/lang/{en,id}.json`.
- **Rust target:** `resources/js/kernel/desktop/{WidgetHost.svelte,widgetLayoutStore.js,Desktop.svelte,ContextMenu.svelte}`, `resources/js/kernel/lang/{en,id}.json`.
- **Change:**
  - apply clean: `widgetLayoutStore.js`. It adds `setWidgetHidden`, `isWidgetHidden`, `applyWidgetLayout`, `stackRailsRight`, `railsAreStacked`, `defaultWidgetLayout` and `clampResizeBox`, and changes `OVERLAY_DEFAULTS` to greeting `{8,3}`, panel `{6,8}`. It is the same upstream file for S1.6; apply it once here.
  - apply clean: `ContextMenu.svelte` (props `hiddenWidgets`, `onShowWidget`, `widgetsStacked`, `onStackWidgets`, `onTidyWidgets`).
  - apply clean: kernel lang. It adds `widgetHost.hide`, `widgetHost.hideHint`, `desktopMenu.showWidget`, `desktopMenu.stackWidgets` and `desktopMenu.tidyWidgets`, and removes `widgetHost.move`.
  - manual merge: `WidgetHost.svelte`. Take upstream's drag strip (`.grid-slot-drag`, grabber pill), close chip (`XIcon`, `setWidgetHidden(key,true)`), resize handles on all surfaces, `clampResizeBox` in `onResize` (anchored opposite edge, max span up to the grid border), and drag/resize starting from `positioned` rather than `layoutFor`. Also take the `visibleSurfaces` hidden filter, the `hiddenNow`/`prevHidden` → `relocateIfOverlapping` block, the new CSS, and delete `resolveResizeCollision`. Keep the Rust reactive surface source (see Notes).
  - manual merge: `Desktop.svelte`. Add the `widgetLayoutStore` imports, `gridWidgetSurfaces`, `widgetLabel`, `hiddenWidgets`, and the ContextMenu props `hiddenWidgets` / `onShowWidget={(key) => setWidgetHidden(key,false)}`. Keep the Rust boot/refresh code (see Notes).
- **Tests to port:** copy `resources/js/kernel/desktop/__tests__/widgetResize.test.js` (free growth; east edge stops before a neighbour; west/north handles keep the right and bottom edges fixed; blocked on both axes keeps the start box; shrinking is never blocked).
- **Depends on:** S1.3 (PUT must accept `hidden`).
- **Verify:** `node --test resources/js/kernel/desktop/__tests__/widgetResize.test.js`, then `pnpm build`. Manual: hide a rail card, show it again from the right-click menu, and resize a rail.

### S1.5 Widget manifests and compact rail cards (tilt, compact system card)
- **Status:** done. The Rust manifests still have the old grids: Metrics `overview` 6×6 with no min, DCalendar `today` 6×4 with no min, NotifyBell `bell` 6×4 with no min, Greeting 5×2, AiChat `panel` 10×6.
- **Upstream:** 50b6bfe, 25ae666, 31651a4. Files: `widgets/{AiChat,DCalendar,Greeting,Metrics,NotifyBell}/manifest.json`, `widgets/DCalendar/frontend/Today.svelte`, `widgets/Metrics/frontend/OverviewWidget.svelte`, `layout/WidgetCard.svelte`.
- **Rust target:** the same files. The Rust manifests keep their `server` (WASM) block. Upstream's `daemon` blocks are not ported.
- **Change:**
  - apply clean (the hunks touch only `grid`): Metrics `overview` {4,4,min 4,3}; DCalendar `today` {4,3,min 4,3}; NotifyBell `bell` {4,3,min 4,3}; Greeting `greeting` {6,4,min 3,2}; AiChat `panel` rowSpan 6→5 (min 5,3 unchanged).
  - apply clean: `Today.svelte` and `OverviewWidget.svelte` (`@container` compact breakpoints), and `WidgetCard.svelte` (gentler tilt on large cards).
  - The Rust desktop loads manifests from `GET /api/widgets` (`widgetLoader.js:96`), and the dlabs-mcp desktop context reads `installed.widgets`. Both read the package dirs, so editing the manifests is enough. [INFERENCE] An already-installed runtime copy keeps the old grid until it is reinstalled.
- **Tests to port:** none upstream beyond S1.3's real-manifest tests.
- **Depends on:** -
- **Verify:** `pnpm build`, `cargo test -p dlabs-mcp --test desktop_context_test` (after S1.3).

### S1.6 Stack/Tidy toggle and wallpaper-aware greeting
- **Status:** done. Rust has no `wallpaperTone.js`, no `lib/luminance.js`, and none of the stack/tidy helpers.
- **Upstream:** 31651a4. Files: `desktop/widgetLayoutStore.js` (`stackRailsRight`, `railsAreStacked`, `defaultWidgetLayout`, `applyWidgetLayout`), `desktop/Desktop.svelte` (`import './wallpaperTone.js'`, ContextMenu `widgetsStacked`/`onStackWidgets`/`onTidyWidgets`), `desktop/wallpaperTone.js`, `lib/luminance.js`, `widgets/Greeting/frontend/Greeting.svelte`.
- **Rust target:** `resources/js/kernel/desktop/`, `resources/js/kernel/lib/`, `widgets/Greeting/frontend/Greeting.svelte`.
- **Change:**
  - copy new: `wallpaperTone.js`. It subscribes to `background` from `backgroundStore.js`, samples a 32px canvas of the upper-centre band, and sets `body[data-wallpaper=light|dark]`, removing it on error. Rust `backgroundStore.js` already exports `background` (line 21) and `DEFAULT_PHOTO_URL` (line 8).
  - copy new: `luminance.js` (`luminanceOf`, `toneFor` with `LIGHT_WALLPAPER_MIN = 0.58`, and `analysisUrl`, which shrinks Unsplash images to `w=64`).
  - apply clean: `Greeting.svelte` (`:global(body[data-wallpaper=...])` ink, `@container greeting` breakpoints).
  - manual merge: `Desktop.svelte` (the import plus the three ContextMenu props, inside the S1.4 merge).
  - Tidy PUTs a layout that holds only `{hidden:true}` entries. S1.3 validation must accept entries that have nothing but `hidden`.
- **Tests to port:** copy `desktop/__tests__/widgetStack.test.js` (stacking by order with no gap; user sizes kept and right-aligned; hidden rails leave no hole; overlays move only when covered; `railsAreStacked` is false on default, true after stacking, false after tidy). Copy `lib/__tests__/luminance.test.js`.
- **Depends on:** S1.4.
- **Verify:** `node --test resources/js/kernel/desktop/__tests__/widgetStack.test.js resources/js/kernel/lib/__tests__/luminance.test.js`, then `pnpm build`.

### S1.7 Clicking the dock icon of the front app minimizes it
- **Status:** done. There is no `windowFocus.js`. Rust `windowStore.js:431` has its own `windowFocused` and no `appIsFocused`. Rust `Desktop.svelte` calls `launch` from the dock.
- **Upstream:** e9eb351. Files: `desktop/windowFocus.js`, `desktop/windowStore.js` (`windowFocused` derived from `isWindowFocused`, plus `appIsFocused(slug)`), `desktop/Desktop.svelte` (`dockClick`).
- **Rust target:** `resources/js/kernel/desktop/{windowFocus.js,windowStore.js,Desktop.svelte}`.
- **Change:**
  - copy new: `windowFocus.js`.
  - apply clean: `windowStore.js`. `hideAllWindowsForApp` already exists at Rust `windowStore.js:585`.
  - manual merge: `Desktop.svelte`. Add `appIsFocused` and `hideAllWindowsForApp` to the import, add `dockClick(app)` (when not a link and the app is focused, hide all its windows; otherwise `launch`), and use it for the dock `DockIcon` `onClick`, both user apps and `systemApp`. Launchpad and desktop icons keep calling `launch`.
  - `sdk/buildCtx.js:73` uses `windowFocused`; its signature is unchanged.
- **Tests to port:** copy `desktop/__tests__/windowFocus.test.js`.
- **Depends on:** -
- **Verify:** `node --test resources/js/kernel/desktop/__tests__/windowFocus.test.js`, then `pnpm build`.

### S1.8 CodeEditor extensions and TypeScript, footer icons, catalog reload
- **Status:** done. Partly n/a: upstream's "serve passes HOME" is `ServeCommand::$passthroughVariables` (`app/Providers/AppServiceProvider.php:65`), which works around `php artisan serve` stripping the environment. The native Rust server inherits the process environment, so there is nothing to port.
- **Upstream:** fb61d72, 57d0e9d. Files: `primitives/CodeEditor.svelte` (`typescript` language plus `ts` alias, `extensions` prop on an `extra` Compartment), `layout/WindowFooterItems.svelte` (icon fix, then zoom icons), `vite.config.js` (`reloadOnCatalogChange`), `docs/00-reference/50-workspace/32-code-editor.md`.
- **Rust target:** the same frontend files and `vite.config.js`.
- **Change:**
  - apply clean: `CodeEditor.svelte`, `WindowFooterItems.svelte`, `32-code-editor.md`.
  - **No new JS dependencies.** TypeScript is `@codemirror/lang-javascript` with `{typescript:true}`. The upstream and Rust `package.json` dependency lists are identical, and `package.json` is not in the range.
  - manual merge: `vite.config.js`. Add only the `reloadOnCatalogChange` plugin (on `handleHotUpdate`, a file matching `/[\\/]lang[\\/][^\\/]+\.json$/` sends `full-reload` and returns `[]`) to the Rust `plugins: [hotFilePlugin(), tailwindcss(), svelte(), reloadOnCatalogChange]`.
  - Do not bring back from upstream: `laravel()`, `bunny` fonts, `server.watch.ignored` for `storage/framework/views`.
- **Tests to port:** none.
- **Depends on:** -
- **Verify:** `pnpm build`. With `pnpm dev`, editing `resources/js/kernel/lang/en.json` should reload the page.

### S1.9 DSystem and DNotify on one PageHeader, plus reference docs
- **Status:** done. Rust `plugins/DSystem/frontend/App.svelte` still uses `<header class="dsys-header"><h2>` and `active = cat.key`. DNotify has no PageHeader or ListSection.
- **Upstream:** f5d4240, ff6df48, 58f6f08. Files:
  - `plugins/DSystem/frontend/{App.svelte,components/LicensePanel.svelte,McpPanel.svelte,UpdatePanel.svelte}`
  - `plugins/DNotify/frontend/{App.svelte,components/Inbox.svelte}`
  - `docs/00-reference/50-workspace/{20-widgets,30-design-system,31-ui-components,01-dock-launchpad-icons}.md`
- **Rust target:** the same paths.
- **Change:**
  - apply clean: `LicensePanel.svelte` (exports `load()`, its reload button moves to the header), `McpPanel.svelte`, `UpdatePanel.svelte`.
  - apply clean: DNotify `App.svelte` (`<PageHeader title={$t('nav.settings')} nav={false}/>`) and `Inbox.svelte` (PageHeader with actions, one `ListSection` per day).
  - apply clean: `01-dock-launchpad-icons.md`.
  - manual merge: DSystem `App.svelte`.
    - Take upstream's `createNavHistory('widget')` with `$: active = $nav.current`, `nav.push(cat.key)` in NavItem, and a single `<PageHeader title={pageTitle} canBack canForward on:back on:forward>`. Its `actions` slot holds the Install button for widget/plugin and the license reload (`licensePanel?.load()`, `bind:this`). Take `SectionTitle` in place of the appearance `<h2>`s.
    - Keep the Rust synchronous install/uninstall: `uninstalling` flag, `api.install(file, true)` (consent), `await load()`, `dispatchEvent('dlabs:packages-changed')`.
    - Do not port upstream's `rebuild`, `pollTimer`, `startPolling` or `ctx.window.setStatus`. The Rust installer returns synchronously and there is no rebuild-status endpoint.
    - Replace `active = res.type...` with `nav.push(...)`.
  - manual merge: docs (see Notes). Take the upstream text, then replace PHP references: `WidgetLayoutController`/`WidgetLayout.php` → `crates/dlabs-http/src/preferences.rs` and `crates/dlabs-mcp/src/tools/desktop_context.rs::resolve_widget_layout`; `widget:uninstall` → `dlabs-server package` / `POST /api/packages/uninstall`.
- **Tests to port:** none (UI).
- **Depends on:** S1.1, S1.2.
- **Verify:** `pnpm build`, `pnpm test:js`. Manual: in DSystem, back/forward across categories; install a zip and it lands on the right category.

### S1.10 Move the daemon and P2P-trust panels to DSystem, delete the legacy kernel dialogs
- **Status:** done. The daemon and P2P-trust categories live in DSystem (`components/{DaemonPanel,P2pTrustPanel}.svelte`, `stores/{caStore,pairingStore,daemonStore}.js`); the seven legacy dialogs, their four stores and three tests are gone.
- **Upstream:** a21d417 (kernel refactor) plus the DSystem side of caa958f/fb19def. Files: `plugins/DSystem/frontend/components/{DaemonPanel,P2pTrustPanel}.svelte` (new), DSystem `App.svelte`, DSystem `lang/{en,id}.json`, `resources/js/kernel/{p2p/caStore.js, p2p/pairingStore.js, desktop/systemHealthStore.js}` (moved from `kernel/desktop/` and `kernel/stores/`), the deletions above, `ContextMenu.svelte`, `Desktop.svelte`, `intentStore.js`, `lib/openIntent.js`.
- **Rust target:** the same paths. Grep `caStore`, `pairingStore`, `systemHealthStore` in `resources/js` before moving, because the Rust side may import them from the old paths.
- **Change:**
  - copy new: `DaemonPanel.svelte`, `P2pTrustPanel.svelte`, their DSystem `lang` entries.
  - manual merge: DSystem `App.svelte` — keep the S1.9 PageHeader shell and add the two new categories; no per-panel headers.
  - take the deletions only when nothing imports them: `rg -n 'TaskDialog|WorkflowDialog|WorkflowStepper|ActivityTimelineModal|ArtifactPreviewModal|DaemonHealthDialog|P2pCaDialog|taskStore|workflowStore|activityStore|taskCrdtBridge' resources/js` must be empty afterwards.
  - move the three stores with `git mv` and update imports; keep any Rust-only additions inside them.
- **Tests to port:** point `resources/js/__tests__/p2p-ca-store.test.js` at the new path; delete the three test files with their stores.
- **Depends on:** S1.9 (DSystem `App.svelte` owner), S1.1.
- **Verify:** `pnpm build`, `pnpm test:js`, then open DSystem and check the Daemon and P2P-trust categories render and act.

### S1.11 Glass menus, pressed buttons, sticky sidebar header and glass-pill inputs
- **Status:** done. Applied `9d8714d`, `bf6f7a0` and `a6cc086` (DMarket `App.svelte` deferred to S4.14); the design-system paragraph was merged by hand.
- **Upstream:** 9d8714d (pressed Button), bf6f7a0 (frosted `.dlabsos-menu`, tokens `--dlabsos-material-menu-bg`/`--dlabsos-material-menu-filter`, `prefers-reduced-transparency` fallback, DCalendar Today in `WidgetCard`), a6cc086 (layout props on `Content`/`ListPane`/`Split`, sticky `Sidebar` header, glass-pill `Input`, `Select` sizing).
- **Rust target:** `resources/css/app.css`, `resources/js/kernel/components/ui/{primitives/Button,primitives/Input,primitives/Select,layout/Content,layout/ListPane,layout/Sidebar,layout/Split}.svelte`, `widgets/DCalendar/frontend/Today.svelte`. No Rust crate changes.
- **Change:**
  - apply clean: every file above, in commit order (`git -C ../core-ori/core diff fb19def a6cc086 -- <file>`).
  - manual merge: `docs/00-reference/50-workspace/30-design-system.md` (menu material row); take the upstream text.
  - The DMarket `App.svelte` part of a6cc086 belongs to S4.14.
- **Tests to port:** none (styling).
- **Depends on:** S1.2 (`ListPane`, `Sidebar`).
- **Verify:** `pnpm build`, `node scripts/build-package-frontend.mjs widgets/DCalendar`. Manual: right-click the desktop and open a Combobox; the menu shows the wallpaper through a blur. With "Reduce transparency" on, it is solid.

### S1.12 DialogHeader, DialogContent, DialogFooter and DialogHost without clipping
- **Status:** done. Applied `ba9a90d`; `DialogHost` now composes the three parts and the footer no longer shrinks away.
- **Upstream:** ba9a90d.
- **Rust target:** `resources/js/kernel/components/ui/layout/`, `components/ui/index.js`, `desktop/DialogHost.svelte`, `desktop/dialogStore.js`, `resources/css/app.css` (`.dlabsos-modal-actions { flex-shrink: 0 }`), docs `00-desktop-kernel.md`, `30-design-system.md`, `31-ui-components.md`.
- **Change:**
  - copy new: `DialogHeader.svelte`, `DialogContent.svelte`, `DialogFooter.svelte`. Their styles sit in `@layer dlabsos.components`.
  - apply clean: `ui/index.js` (three exports), `DialogHost.svelte`, `dialogStore.js`, `app.css`, `00-desktop-kernel.md`, `31-ui-components.md`.
  - manual merge: `30-design-system.md`, after S1.11 touched the same file.
  - Prebuilt package frontends get the new exports through `resources/js/kernel/shared/ui.js` (`export *`). The DMarket `StoreProfileDialog.svelte` part belongs to S4.14.
- **Tests to port:** the new case in `resources/js/__tests__/design-system-audit.test.js` (barrel exports, `@layer`, `DialogHost` uses the three parts, `.dlabsos-modal-actions` does not shrink).
- **Depends on:** S1.11 (`app.css` order).
- **Verify:** `node --test resources/js/__tests__/design-system-audit.test.js`, `pnpm build`. Manual: open a long confirm dialog in a short window; the footer stays visible.

### S1.13 Desktop icons: live drag preview and Delete/Backspace removes the selection
- **Status:** done. Applied `48aabf2` and `41059d8`; `removeIcons()` has its own test.
- **Upstream:** 48aabf2 (reactive preview through the same `moveSelection` collision resolution as the drop), 41059d8 (`removeIcons()` in `desktopIconStore.js`, `removeIcon()` delegates to it; the layer is focusable with `tabindex="-1"`; keys act only while an icon or the layer holds focus, never from a text field).
- **Rust target:** `resources/js/kernel/desktop/{DesktopIcons.svelte,desktopIconStore.js}`, `docs/00-reference/50-workspace/01-dock-launchpad-icons.md`. Rust persists icons through `PUT /api/desktop-icons` in `crates/dlabs-http/src/preferences.rs`; one save covers the whole removal, so no backend change.
- **Change:** apply clean, both commits in order, including the doc.
- **Tests to port:** none upstream. Add a JS test for `removeIcons()` (removes every id in one save, leaves unknown ids alone) in `resources/js/kernel/desktop/__tests__/`.
- **Depends on:** -
- **Verify:** `pnpm test:js`, `pnpm build`. Manual: drag an icon (the tile follows the pointer and previews its cell); rubber-band two icons and press Delete (both shortcuts go, the apps stay in Dock and Launchpad); typing Backspace in a window does nothing to the desktop.

### S1.14 Post-onboarding feature showcase
- **Status:** done. `WelcomeShowcase.svelte` ships with the four images bundled through Vite (`resources/assets/onboarding/`), the boot payload carries `featureTourSeen`, and `POST /api/onboarding/tour-seen` upserts the setting.
- **Upstream:** e3b808c. Five pages shown once after onboarding and again from the desktop context menu (`desktopMenu.welcomeTour`); `?tour=1` previews it. Backend: `DesktopController` adds `featureTourSeen` (setting `feature_tour_seen === true`) to the boot data; `OnboardingController::markTourSeen` upserts the setting and returns `{"featureTourSeen": true}`; `completeOnboarding()` opens the tour.
- **Rust target:** `crates/dlabs-http/src/shell.rs` (boot payload next to `onboarded`, same settings query), `crates/dlabs-http/src/preferences.rs` (`mark_tour_seen` beside `complete_onboarding`), `crates/dlabs-http/src/router.rs` (route), `resources/js/kernel/desktop/{WelcomeShowcase.svelte,onboardingStore.js,Desktop.svelte,ContextMenu.svelte}`, `resources/js/kernel/lang/{en,id}.json`, `docs/00-reference/50-workspace/60-lock-onboarding.md`.
- **Change:**
  - copy new: `WelcomeShowcase.svelte`; apply clean: the other frontend files and the doc.
  - backend: `POST /api/onboarding/tour-seen` is idempotent (one `feature_tour_seen` row).
  - images: upstream adds four `public/images/onboarding/feature-{desktop,ai,plugins,p2p}.png` (about 1.2 MB each), all referenced by absolute `/images/...` paths. They 404 in Rust, because only `/build/*` is served. Import them from the component through Vite so they ship hashed in `public/build` and inside the desktop bundle. A generic `/images/*` route is the alternative; it also needs the desktop bundle to carry `public/images`.
- **Tests to port:** `tests/Feature/OnboardingTest.php::test_mark_tour_seen_persists_and_is_idempotent` as a `crates/dlabs-http` test (two posts, one row, boot payload then reports `featureTourSeen: true`).
- **Depends on:** S1.10 (`ContextMenu.svelte` and `Desktop.svelte` are touched there first).
- **Verify:** `cargo test -p dlabs-http`, `pnpm build`. Manual: a fresh profile shows the tour once after onboarding; the context menu reopens it; the images load in the desktop app.

### S1.15 Liquid Glass default material, menu and sidebar hover stability
- **Status:** done. Twelve files applied clean from `6328ae0` (`app.css`, the two menus, `ui/index.js` export, `StatTile`, `WidgetCard`, new `LiquidGlassDefs.svelte`, `Background`, `DesktopIcon`, `DockContextMenu`, `DockIcon`, `AiChat.svelte`); `Desktop.svelte` merged by hand (import/mount of `LiquidGlassDefs`, dock `::before` glass layer, `.is-scrolling` inset, reduced-transparency fallback), and the design-system doc sentence took upstream's Liquid Glass wording.
  - **Verified:** `pnpm build` and `pnpm test:js` (1223) pass; `widgets/DCalendar` builds. In the dev app the dock `::before` computes `rgba(20,27,37,0.42)` + `blur(4px) saturate(1.65)`, the SVG filter definitions mount once, and widget cards render glass. The context menu could not be opened in the headless browser (its pointer path needs a real user), so menu glass is verified by the applied CSS and computed tokens only.
- **Upstream:** `6328ae0`. `resources/css/app.css` (+98), new `layout/LiquidGlassDefs.svelte` (SVG filter/turbulence definitions), `desktop/{Desktop,DesktopIcon,Background,DockContextMenu}.svelte`, `ui/index.js` (export), `WidgetCard`/`StatTile`, `ContextMenu`/`DropdownMenu` hover, `docs/00-reference/50-workspace/30-design-system.md`.
- **Rust target:** the same paths; `WidgetCard`, `StatTile` and the menus already carry the S1.11 glass vocabulary, so this is a patch on top.
- **Change:** apply clean per file; the CSS block replaces the S2.11 menu material tokens, so take the whole `app.css` hunk instead of merging line by line. `LiquidGlassDefs` is a new component that `Desktop.svelte` mounts once.
- **Tests to port:** the design-system audit additions, if any.
- **Depends on:** S1.11, S1.12.
- **Verify:** `pnpm build`, `pnpm test:js`, `node scripts/build-package-frontend.mjs widgets/DCalendar`. Manual: menus, the sidebar hover, and the System/DCalendar widget cards under the reduce-transparency setting.

## Notes
- **Apply labels are a scan result.** "apply clean", "copy new" and "manual merge" come from running `git apply --check` of each file's upstream diff (`684a272..57d0e9d`, and `fb19def..e3b808c` for S1.11-S1.14) against the Rust tree; which commit a file belongs to is [INFERENCE] where several commits touch it. Re-run the check per file before applying.
- **`Desktop.svelte` diverged because of Rust widget loading.** Rust loads widget manifests at runtime (`widgetLoader.js:78-126`: `widgetSurfaces` store, `loadWidgets()`/`reloadWidgets()` via `GET /api/widgets`), boots with `loadWidgets()` in `maybeBoot` (line 439), and has `refreshPackages` plus a `dlabs:packages-changed` listener. Upstream uses `listWidgetSurfaces()` once at module scope. Merge with `$: gridWidgetSurfaces = $widgetSurfaces.filter(s => s.kind==='rail'||s.kind==='overlay')`, a reactive `widgetLabel`, and keep all Rust boot and refresh code.
- **`WidgetHost.svelte` diverged for the same reason.** Rust uses `$: surfaces = $widgetSurfaces` with reactive rail and overlay lists, and replaced the one-shot `onMount` core-gate check with `refreshCoreBlocked(gridSurfaces)` guarded by `gateSeq`. Keep both and port the rest of upstream around them.
- **`vite.config.js` diverged** because Rust dropped `laravel-vite-plugin` and added `hotFilePlugin` (`public/hot`), `sharedEntries` (shims for prebuilt packages), `base: '/build/'`, `build.outDir`, `manifest`, and `preserveEntrySignatures: 'strict'`.
- **`DSystem/App.svelte` diverged** because Rust replaced upstream's queued rebuild with a synchronous WASM install/uninstall that requires consent (`api.install(file, true)`), plus a `dlabs:packages-changed` broadcast.
- **The docs diverged because they lag, not because of Rust-specific text.** The Rust copies never got earlier upstream doc edits, even where the code was ported: Rust `31-ui-components.md` lacks the SidebarProfile row and Row `iconTint`/`value`/`chevron`, although both exist in code; `20-widgets.md` still says "metrics: 3 rail cards" and `kernel/widgetContext.js`, while Rust uses `sdk/buildCtx.js`. I found no Rust-only content in these three docs, so take upstream wholesale and then fix the PHP paths.
- **Pitfall in `widgetLayoutStore.js`.** `layoutFor` still computes the rail row from the order index. The cumulative stack exists only in WidgetHost `positioned` and in PHP `resolveAll`, so the Rust MCP port must follow `resolveAll`, not `layoutFor`. The ASCII diagrams in `desktop_ascii.rs` do not filter hidden widgets upstream either.
- **Order:** apply `widgetLayoutStore.js` once (S1.4 already covers S1.6's helpers), and keep `Desktop.svelte` as a single manual merge covering S1.4, S1.6 and S1.7.
- **AiChat:** other files in the range (`AiChat.svelte`, `chatStore.js`, `turnPoller.js`, lang, daemon) belong to the agent area. Only the AiChat manifest grid is in scope here.