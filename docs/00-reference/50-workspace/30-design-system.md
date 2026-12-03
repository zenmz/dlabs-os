# Design System (`@dlabsos/ui`)

Rules, tokens, and CSS architecture for plugin/widget UI. Components: [`31-ui-components.md`](31-ui-components.md), [`32-code-editor.md`](32-code-editor.md), [`33-diagram.md`](33-diagram.md). Live catalog: plugin DKit (`plugins/DKit/README.md`); component lists are not copied here.

## Rules

- Plugins **must** use `@dlabsos/ui` components and `--dlabsos-*` tokens; no raw `class="dlabsos-*"` (use the wrapper), no rebuilt sidebar/nav/list/row/badge CSS. Forms/tables = plain HTML. Package-specific patterns may use local Svelte-scoped style, still on tokens (no hardcoded colors).
- Custom packages are gitignored in core, so Tailwind never scans them: a utility class used only by a custom package is not generated. Lay out with `Stack` (`fill`/`scroll`/`pad`), `Grid`, `SplitPane`, and `Content flush` instead of utility classes.
- Control size is `md`: use `Button`, `Input`, `Select`, `Tabs`, `ButtonGroup`, `StatusDot`, `PinInput`, `CardFrame` **without** `size`. `size="sm"` appears only in DKit examples. Never shrink font/padding via `:global()`. Compact internal affordances (tab ×, `TreeView`/`ListItem` row actions, `Badge variant="count"`) are sized by `--dlabsos-affordance-size` inside the component.
- `@dlabsos/*` is a peer dependency: not vendored into `plugin:pack`/`widget:pack` zips.
- Contract is additive and backward compatible: never rename/remove props or atoms other plugins use.
- Diagrams are a core capability: never import `mermaid`, `@dbml/parse`, or `dompurify` in a package ([`33-diagram.md`](33-diagram.md)).

## Three layers

| Layer | Form | Specificity |
|---|---|---|
| Native baseline | Plain elements styled by `app.css` (`@layer dlabsos-base`): `input`, `select`, `textarea`, `table`, `kbd`, `code`, `hr`, `range`, `button`; no class | `:where()` `(0,0,0)` |
| Utility atom | Global `.dlabsos-*` classes in `app.css` | class `(0,1,0)` |
| Scoped component | Svelte components in `resources/js/kernel/components/ui/` | Svelte scope hash (wins) |

Prefer the wrapper component over the raw atom. Removed: classes `dlabsos-input|select|textarea|table|kbd|slider|btn*`, `<StatusBar>`/`.dlabsos-statusbar`, `<Sidebar title>`. Native `<button>` is `white-space: nowrap` (`:where(button)`); wrap via `wrap={true}`, `.wrap`, or `.whitespace-normal`.

Window footer status is `ctx.window.setStatus(...)` and the right panel `ctx.window.inspector` ([kernel](00-desktop-kernel.md#window-chrome-footer--inspector-ctxwindow)); both are flex children, so plugins add no `padding-bottom`.

## Aliases (`vite.config.js`)

| Alias | Path | Content |
|---|---|---|
| `@dlabsos/ui` | `resources/js/kernel/components/ui` | Components (barrel `index.js`, also `resolveIcon`); import via the barrel |
| `@dlabsos/shared` | `resources/js/kernel/components` | `icons.js`, `InfoTooltip.svelte`, `draggableDialog.js`, `motion.js`, `DlabsLogo.svelte`, `BrandBackdrop.svelte` |
| `@dlabsos/i18n` | `resources/js/kernel/lib/i18n` | [`90-i18n.md`](90-i18n.md) |

## Tokens

Defined on `<body>` in `app.css`; used via `var()`, never `@theme` (they switch light/dark via `[data-theme]`).

- Scale: `--dlabsos-space-1..6`, `--dlabsos-radius-sm/md/lg/xl/full`, `--dlabsos-fs-xs/sm/md/lg/xl`, display `--dlabsos-fs-2xl/3xl/display`, `--dlabsos-fw-light/regular/medium/semibold/bold`, `--dlabsos-shadow-sm/md/lg`. New components use tokens, not literals, for spacing/radius/shadow/font-size.
- Category colors: `--dlabsos-purple`, `--dlabsos-orange` (with `-rgb`), besides `blue`/`green`/`warn`; no hex fallback; `orange` is not a status color.
- Units: `rem`/tokens for layout; `px` only for hairline borders (1–3px), pixel-space resize math, Lucide icon `size`.
- Motion (`@dlabsos/shared/motion`, GSAP): `dur.fast/base/slow/intro`, `ease.out/inOut/back`, `shake(node)`, `drawStroke(path)`. Use presets, not ad-hoc numbers.
- Theme switch adds `body.theme-transition` for ~450 ms (skipped on first render and under `prefers-reduced-motion`). Skins: [`40-skins.md`](40-skins.md).

## Window surface / glass contract

`WindowChrome`/`Window.svelte` decide solid vs glass: focused → `--dlabsos-surface-strong` (opaque); unfocused → `--dlabsos-surface` + `backdrop-filter: blur`. `.desktop-window-body` is transparent. **A plugin root must not paint an opaque `background`.** Chrome zones (activity bar, tab bar, sidebar, status bar) use `--dlabsos-surface-soft`; reading zones (editor, terminal, table, card) use `--dlabsos-panel-bg`.

`--dlabsos-panel-bg`, `--dlabsos-panel-bg-muted`, `--dlabsos-input-bg` become semi-transparent on unfocused non-fullscreen windows. Floating elements (`.dlabsos-menu`, `.dlabsos-modal`, `.dlabsos-dialog-frame`, `.dlabsos-cmdk`, `.dlabsos-floating`, `.dlabsos-popover-content`, `.dlabsos-tooltip-content`) stay opaque via one `:where(...)` rule in `app.css` resetting the tokens to `--dlabsos-panel-bg-solid`, `--dlabsos-panel-bg-muted-solid`, `--dlabsos-input-bg-solid`. **Register new floating elements in that rule.** The menu panel itself (`.dlabsos-menu`: context menus, `Menu`, `Combobox` list) and `.dockmenu-visual` use the default Liquid Glass material (`--dlabsos-material-menu-bg` / `--dlabsos-liquid-tint`, `--dlabsos-liquid-shine` specular bevel, and `--dlabsos-liquid-filter` `#dlabsos-liquid-glass` mounted once in `Desktop.svelte` via `LiquidGlassDefs`): menus are small and short-lived, so the blur + displacement stays off the GPU budget that rules it out for windows; `prefers-reduced-transparency` turns it solid. The Dock uses one shared Liquid Glass backdrop on `.desktop-dock::before` rather than per-icon `backdrop-filter`s, while `DockIcon` and `DesktopIcon` use `--dlabsos-liquid-tint`, `--dlabsos-liquid-shine`, and `--dlabsos-liquid-ease`. Desktop widgets wrap their content in `WidgetCard` (Liquid Glass card) rather than `Card`. Verify: click another window (glass), refocus (solid).

## Standard window anatomy

Every plugin window is assembled from `@dlabsos/ui` parts in this order; a plugin builds no title bar or content header of its own.

```
Split
├─ Sidebar key="{slug}"      leading column: traffic lights in its top strip, optional <Input type="search">,
│                            SidebarProfile, NavItem (tinted tile, solid blue when active), .dlabsos-nav-gap between groups
└─ Content                   the scroller
   ├─ PageHeader             sticky glass band: < | > pill, title, actions slot; content scrolls under it
   ├─ SectionTitle           heading above each group
   └─ SettingsList > Row     grouped rows: iconTint tile, title, value, chevron
```

Window types:

| Type | Shape | Example |
|---|---|---|
| Settings | `Sidebar` + `PageHeader` + `SectionTitle`/`SettingsList` groups | DSystem |
| Store / browse | `Sidebar` + `PageHeader align="center"` (title only) or with nav on detail pages; hero, grid or carousel scroll under the band | DMarket |
| List / detail (three-pane) | `Sidebar` + `ListPane` + detail `Content flush` topped by `Toolbar pane`; tree below | DVault |
| Toolbar-led | no leading sidebar; `Toolbar windowBar` fills the top zone beside the traffic lights | DCalendar, editors |

The list / detail type:

```
Split
├─ Sidebar key="{slug}" bind:collapsed   slot actions: round icon Buttons right of the traffic lights (new, toggle sidebar);
│                                        SectionTitle group labels, NavItem tile={false} with a trailing count
├─ ListPane key="{slug}-list"            bar-height header: title + subtitle, slot leading (toggle while folded), slot actions ("…")
│  └─ ListSection title="Previous 7 Days"   sticky heading, inset hairlines
│     └─ ListItem tone="neutral"         title, caption (date) + description (preview), slot footer (folder), slot trailing thumbnail
└─ Content flush
   ├─ Toolbar pane                       ButtonGroup variant="capsule" clusters, slot end: <Input variant="pill" icon="search">
   └─ detail body                        its own scroller
```

Rules:

- One `PageHeader` per page, as the **first child** of a padded `<Content>`; it cancels the padding, sticks to the top and gains a hairline once `Content` scrolls (`.is-scrolled`). Inside `<Content flush>` or another scroller it is not sticky. Its band is the one place a blur is allowed (`--dlabsos-material-bar-bg`/`--dlabsos-material-bar-filter`); an unfocused window resets the filter to `none`, and `prefers-reduced-transparency` turns the band solid.
- Show the pill only when the window has history: drive `canBack`/`canForward` from `createNavHistory` (`@dlabsos/ui`, `kernel/lib/navHistory.js`), a store of `{ current, canBack, canForward }` with `push`/`replace`/`back`/`forward`; pushing the current entry again is ignored and objects compare shallowly. Entries restored while booting use `replace`, so they are not a step back. Otherwise `nav={false}`.
- Page actions (install, reload, new) go in the `actions` slot, not in a second bar under the header.
- Three-pane: one `ListPane` per window; the detail column starts with `<Toolbar pane>` when it carries tool clusters, or with a `PageHeader` when it is a page with a title. Every column's top band has the window-bar height, so the list header, the detail toolbar and the traffic lights share one line.
- Folding the sidebar: the plugin owns `collapsed` (`<Sidebar bind:collapsed>`) and puts the same `panel-left` toggle in the Sidebar `actions` slot and, while folded, in the next column's `leading` slot (or the `PageHeader`/`Toolbar pane` start). Persisting the state is up to the plugin.
- Grouped icon actions use `ButtonGroup variant="capsule"` (`separated` for hairlines), a lone round action `<Button iconOnly round variant="secondary">`, and a toolbar search field `<Input variant="pill" icon="search">`.
- Drag: empty chrome, the `PageHeader` band, the `ListPane` header, a `Toolbar pane` and any `[data-window-drag]` element drag the window inside the top zone (`--dlabsos-window-bar-h`); buttons, inputs, links, `[role]`, `[tabindex]` and `[data-no-window-drag]` never start a drag. Double-click on the band zooms.

## Focus ring & form semantics

- Focused form controls get one brand ring (`box-shadow` + `border-color` from `--dlabsos-blue`) defined in `app.css`. A bare input inside a composite (search pill, command palette) shows focus on the wrapper via `:focus-within`; use `<Input icon>` (`.dlabsos-input-icon`) for the search pill.
- `Input`/`Textarea`/`Select` forward `$$restProps` (needed for implicit `<form>` submission). Dialog keys belong to `Modal.svelte` ([kernel](00-desktop-kernel.md#dialogs-and-confirmation-ctxui)); non-dialog surfaces use `<form on:submit|preventDefault>`. Key predicates live only in `kernel/lib/formKeys.js` (`isEnterSubmit`, `isCommandEnter`, `isComposing`, `composerKeydown`, `commitOnEnter`).

## Library dependencies

Wrapped and themed to tokens: `bits-ui`, `svelte-sonner`, `codemirror` 6 (+lint, autocomplete), `@tiptap/*` (+ `yjs`, `y-protocols`, `@tiptap/y-tiptap` for realtime co-editing), `embla-carousel-svelte`, `@tanstack/svelte-virtual`, `svelte-dnd-action`, `apexcharts`, `mermaid` + `@dbml/parse` + `dompurify`, `plyr`, `viewerjs`, `docx-preview` + `xlsx`. Override library looks to `--dlabsos-*`; never let defaults leak. Heavy libraries used by only some screens load via `import()` inside the component (guard: `design-system-audit.test.js`).

## Sidebar width

`<Sidebar>` and `<ListPane>` share the drag logic in `kernel/lib/columnResize.js` and render a `col-resize` handle (`.dlabsos-sidebar-resizer`) as a flex **sibling** of `<aside>`. Width (clamp 160–520 px, double-click = default 12rem) persists server-side across plugins: `GET`/`PUT /api/sidebar-widths` (`Workspace\SidebarWidthController`, `Setting` `sidebar_widths`, `{slug: px}`) via `kernel/lib/sidebarWidth.js` (one GET, debounced PUT at `pointerup`). Set prop `key` to the plugin slug (`<Sidebar key="dproject">`); without `key` it drags but does not persist. Props: `resizable`, `min`, `max`.

## Toast

`ctx.ui.toast(msg | { message, variant, title, duration })`: core-owned (`kernel/desktop/toastStore.js`, `ToastHost.svelte`); packages build no toasts.

## Utility atoms

Each has a wrapper component:

- Layout: `.dlabsos-split` `<Split>`, `-content` `<Content>`, `-grid` `<Grid>`, `-stack` `<Stack>`.
- Nav/list: `-sidebar` (+`-resizer`), `-nav-item` (+`.is-active`/`.is-selected`), `-list`, `-row` (+`-icon/-main/-title/-desc`), `-row-kv`, `-menu` (+`-item/-sep/-chevron`), `-toolbar` (+`-spacer`), `-field*`, `-check`, `-vlist`.
- Indicators: `-status-dot` (+`.is-*`, `-sm`), `-status-text` (+`.is-running/-stopped/-warn/-neutral`), `-badge` (+`-accent/-success/-warn/-neutral`), `-tag`, `-spin`, `-divider-line`, `-input-icon`.
- Text/other: `-section-title` (bold content heading; small muted group label inside a sidebar), `-muted`, `-empty`, `-modal-actions`, `-modal-error` (dialog header/content/footer standard: [`31-ui-components.md`](31-ui-components.md#dialogs-header-content-footer)).

## CSS architecture (core · desktop · plugin · widget)

Tailwind v4 CSS-first. Layer order is declared **before** `@import 'tailwindcss'`:

```
@layer theme, base, dlabsos-base, components, dlabsos.components, utilities;
```

| Layer | Content |
|---|---|
| `theme` | `@theme` static tokens (font) |
| `base` | preflight + runtime `--dlabsos-*` + light/dark switch |
| `dlabsos-base` | native baseline + focus ring |
| `components` | utility atoms `.dlabsos-*` |
| `dlabsos.components` | scoped `@dlabsos/ui` component CSS |
| `utilities` | Tailwind utilities |
| unlayered | plugin/widget Svelte-scoped styles |

Traps:
- The `@layer …;` statement must precede `@import 'tailwindcss'`, else `dlabsos-base` is appended last and beats utilities. Verify in built CSS.
- `dlabsos.components` must be named in that statement right before `utilities` (it is wrapped inside each component's `<style>`); otherwise it gets the highest priority and utilities like `class="w-full"` on `<Button>` lose.
- Native baseline wins over preflight by layer order, so selectors are uniform `:where()`; no specificity tricks.
- A class passed to a child component (`<SectionTitle class="x">`) gets no scope hash: use `:global(.x)`.

Unlayered module styles beat layered rules, so overriding a component needs only `:global(.dlabsos-card){…}`; scope it to the plugin (`.my-plugin :global(.dlabsos-card){…}`) so it does not leak. Kernel chrome (`WindowChrome`, `Toaster`) is not layered.

| Layer | Lives in | Prefix | Override |
|---|---|---|---|
| Core / design system | `app.css` + `@dlabsos/ui` | `--dlabsos-*` · `.dlabsos-*` | baseline |
| Desktop chrome | `resources/js/kernel/desktop/*` | `.desktop-*`, `body.desktop-body` | kernel-internal; packages must not use `.desktop-*` |
| Plugin / Widget | `plugins\|widgets/{slug}/` | `{slug}-*` | may override locally |

Per-module override: **(a)** redefine `--dlabsos-*` in the module container (`.dwebenv-root { --dlabsos-blue: #… }`); **(b)** `.module-root :global(.dlabsos-card){…}`. Colors stay on tokens.

## Rejected alternatives

- `size="sm"` per dense context (toolbar, table) — each package interprets "dense" differently.
