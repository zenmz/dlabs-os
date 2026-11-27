# Dock, Desktop Icons, Launchpad

Kernel surfaces in `resources/js/kernel/desktop/`. Window manager/dialogs: [`00-desktop-kernel.md`](00-desktop-kernel.md).

## Dock

Left-edge rail (`position: fixed; left; top: 50%`), individual glass icons (`border-radius: 0.9rem`, `backdrop-filter: blur(20px)`). Taskbar (minimized windows) top-center.

| File | Role |
|---|---|
| `kernel/desktop/dockStore.js` | `dockOrder` + `dockHidden`; `loadDock()` once; `saveDockOrder()`/`saveDockHidden()` via `GET`/`PUT /api/dock-order` (`Setting dock_order`/`dock_hidden`, not `localStorage`). PUT sends **only changed fields** and the controller writes per field (else reorder empties the hidden list and vice versa). `orderApps()` merges stored order with live `/api/plugins`. |
| `kernel/lib/dockLayout.js` | `computeDockLayout()` → `{icon, gap, cols, scroll}`; `insertionIndex()` for drag-reorder. Tested. |

Reorder = press-and-hold then drag (short click opens the app; small threshold). A dock click on the app already in front (`appIsFocused`, same rule as the active-window highlight) minimizes its windows instead (`dockClick()`); a minimized or covered app is restored/raised. Launchpad and desktop shortcuts keep plain `launch()`, `svelte/animate` `flip`. `dsystem` is **always pinned** below the divider, outside reorder.

### Membership

Rail = all apps **minus** `dock_hidden` (opt-out, so a newly installed plugin appears by itself). Remove via dock icon right-click ("Remove from Dock") or Launchpad tile right-click ("Add to Dock"/"Remove from Dock"). Launchpad receives the **full** list (`userApps`).

`dsystem` cannot be removed: menu item hidden **and** `DockOrder::PINNED_SLUGS` rejects it in the controller. Plugin uninstall calls `DockOrder::removeHidden()` next to `DockOrder::remove()` (a leftover hidden slug would hide a later plugin with the same slug).

### Two-column rail

Degradation order, stop at the first that fits: (1) one column full size → (2) one column, icon+gap 48px→32px → (3) two columns full size → (4) two columns shrinking → (5) two columns minimum + scroll. The second column comes **after** shrinking (a wider rail eats desktop area).

- `.desktop-dock` is a **grid**; `--dock-cols` set inline from `computeDockLayout()`. Launchpad icon, both dividers, and the DSystem block use `grid-column: 1 / -1`.
- Drag-reorder **must not** compare Y only (adjacent icons in two columns share Y). `insertionIndex()` compares X *and* Y in reading order; the drag threshold is 2D (`Math.hypot`).

## Desktop icons

App shortcuts: double-click opens via `Desktop.svelte` `launch()` (handles `app.link` + dedup, **not** `openWindow()`), drag snaps to a grid and shows the exact landing cell (collisions resolved) while dragging, multi-select. Delete or Backspace removes the selected shortcuts (`removeIcons()`), only while an icon or the icon layer holds focus so keys pressed in a window never reach them. Anchored from the left after the dock rail; positions persist server-side.

| File | Role |
|---|---|
| `kernel/lib/desktopIcons.js` | Pure, tested: `gridMetrics()`, `cellToRect()`/`pointToCell()`, `findFreeCell()` (Chebyshev ring + Euclidean tie-break), `cellsInRect()`, `moveSelection()`, `arrangeAll()`, `firstFreeCell()`. |
| `kernel/desktop/desktopIconStore.js` | `desktopIcons` + `selectedIcons`; `GET`/`PUT /api/desktop-icons` (`Setting desktop_icons`, server-only). |
| `kernel/desktop/DesktopIcons.svelte` / `DesktopIcon.svelte` | Layer (render, selection, rubber band, multi-drag) / one tile. |

Rules:
- **LEFT anchor:** the right edge holds the widget rail. Column 0 = right of the dock; reserved room (`railWidth`) is **measured from the rail's `getBoundingClientRect()`** after `tick()`, not computed from `dockIconSize × dockCols`.
- The layer renders inside `.desktop-backdrop`, **before** `<WidgetHost />` (follows Space `translateY`; widgets win overlaps).
- The `ContextMenu` wrapper must be `display: contents` (`triggerClass`); otherwise a zero-height `<div>` breaks the `event.target === layerEl` empty-area check and the rubber band never starts. Same for Launchpad tiles in `<Grid>`.
- Escape uses the **bubble** phase on window, no `stopPropagation` (capture swallowed Launchpad's Escape).
- `openContextMenu()` adds `.desktop-icon` to its selectors, **not** the layer (that kills the wallpaper menu).
- Validate `items` with `present`, not `required`: deleting the last shortcut sends `[]` and a 422 is swallowed by the store ([logging](00-desktop-kernel.md#save-and-load-failures--csrf-liblogjs)).
- `api/desktop-icons` is CSRF-exempt in `bootstrap/app.php`, like `api/dock-order`.

## Launchpad ("Applications")

Floating panel for finding apps; a **kernel surface** (`Launchpad.svelte`), not a plugin: not uninstallable, no license.

- App list comes as props from `Desktop.svelte` (`userApps` + `dsystem`, via `orderApps()`); it does **not** fetch `/api/plugins` (data loads after unlock + onboarded, `maybeBoot()`).
- Launch via prop `onLaunch` = `launch()`; never `openWindow()` directly.
- Overlay uses `<Modal bare shadow={false} draggable={false}>` (backdrop, focus trap, Escape with `stopPropagation`; a leaking Escape would trigger `exitSpace()`).
- Categories from manifest `category` ([`10-plugins.md`](10-plugins.md)); unknown → **Other**; tabs only for populated categories, hidden if only "All".
- Fallible logic (categories, search ranking, arrow navigation) lives in `kernel/lib/launchpad.js` with `kernel/lib/__tests__/launchpad.test.js` (no Svelte component test harness). ArrowUp/Down column count comes from `getComputedStyle().gridTemplateColumns` of the laid-out grid.

| Entry point | Notes |
|---|---|
| Topmost dock icon | Pinned outside `.desktop-dock-flip` (not in `dock_order`); anchor slug `launchpad` (avoids clashing with genie-minimize targets). |
| `F4` / `⌘⇧A` | Checked **before** the `isEditableTarget` guard. `⌘Space` taken by Spotlight, `⌘K` by `CommandPalette`. |
| Desktop right-click | Top item `Applications…` in `ContextMenu.svelte`. |
| **Bottom-right** hot corner | 8×8 px zone + 250 ms delay, faint pill, hides when `inSpace`. Not bottom-left (dock height grows to `viewport-20px`, pill at `viewport-32px` would overlap). |

The panel renders as a sibling of `DialogHost`/`ToastHost`, **not** inside `.desktop-backdrop` (its `translateY` would drag it off-screen). Hotkeys/hot corner are guarded by `$locked`/`$onboarded` (their global listeners live while the lock screen covers the desktop).

Visual rules:
- No *glass* tokens for elements ON a glass panel (invisible in light theme): tiles use `--dlabsos-panel-bg-muted` + `--dlabsos-panel-border`; inner dividers `--dlabsos-divider-solid`.
- `flex-shrink: 0` on header and meta row (else tab text is cut on short viewports).
- Tile highlight = ring `0 0 0 3px rgb(var(--dlabsos-blue-rgb) / .35)` + `translateY(-2px)`, not solid fill.
- No `title` attribute for descriptions (slow native tooltip); show the highlighted app's description in the always-present caption row.
- Scrollable grid needs an edge `mask-image` fade (`buildDockMaskImage()` pattern), re-evaluated on `results` **and** `resize` (panel height is `78vh`).
- `::-webkit-search-cancel-button` is disabled globally in `app.css`.
