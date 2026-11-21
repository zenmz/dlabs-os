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

`--dlabsos-panel-bg`, `--dlabsos-panel-bg-muted`, `--dlabsos-input-bg` become semi-transparent on unfocused non-fullscreen windows. Floating elements (`.dlabsos-menu`, `.dlabsos-modal`, `.dlabsos-dialog-frame`, `.dlabsos-cmdk`, `.dlabsos-floating`, `.dlabsos-popover-content`, `.dlabsos-tooltip-content`) stay opaque via one `:where(...)` rule in `app.css` resetting the tokens to `--dlabsos-panel-bg-solid`, `--dlabsos-panel-bg-muted-solid`, `--dlabsos-input-bg-solid`. **Register new floating elements in that rule.** Verify: click another window (glass), refocus (solid).

## Focus ring & form semantics

- Focused form controls get one brand ring (`box-shadow` + `border-color` from `--dlabsos-blue`) defined in `app.css`. A bare input inside a composite (search pill, command palette) shows focus on the wrapper via `:focus-within`; use `<Input icon>` (`.dlabsos-input-icon`) for the search pill.
- `Input`/`Textarea`/`Select` forward `$$restProps` (needed for implicit `<form>` submission). Dialog keys belong to `Modal.svelte` ([kernel](00-desktop-kernel.md#dialogs-and-confirmation-ctxui)); non-dialog surfaces use `<form on:submit|preventDefault>`. Key predicates live only in `kernel/lib/formKeys.js` (`isEnterSubmit`, `isCommandEnter`, `isComposing`, `composerKeydown`, `commitOnEnter`).

## Library dependencies

Wrapped and themed to tokens: `bits-ui`, `svelte-sonner`, `codemirror` 6 (+lint, autocomplete), `@tiptap/*`, `embla-carousel-svelte`, `@tanstack/svelte-virtual`, `svelte-dnd-action`, `apexcharts`, `mermaid` + `@dbml/parse` + `dompurify`, `plyr`, `viewerjs`, `docx-preview` + `xlsx`. Override library looks to `--dlabsos-*`; never let defaults leak. Heavy libraries used by only some screens load via `import()` inside the component (guard: `design-system-audit.test.js`).

## Sidebar width

`<Sidebar>` renders a `col-resize` handle (`.dlabsos-sidebar-resizer`) as a flex **sibling** of `<aside>`. Width (clamp 160–520 px, double-click = default 12rem) persists server-side across plugins: `GET`/`PUT /api/sidebar-widths` (`Workspace\SidebarWidthController`, `Setting` `sidebar_widths`, `{slug: px}`) via `kernel/lib/sidebarWidth.js` (one GET, debounced PUT at `pointerup`). Set prop `key` to the plugin slug (`<Sidebar key="dproject">`); without `key` it drags but does not persist. Props: `resizable`, `min`, `max`.

## Toast

`ctx.ui.toast(msg | { message, variant, title, duration })`: core-owned (`kernel/desktop/toastStore.js`, `ToastHost.svelte`); packages build no toasts.

## Utility atoms

Each has a wrapper component:

- Layout: `.dlabsos-split` `<Split>`, `-content` `<Content>`, `-grid` `<Grid>`, `-stack` `<Stack>`.
- Nav/list: `-sidebar` (+`-resizer`), `-nav-item` (+`.is-active`/`.is-selected`), `-list`, `-row` (+`-icon/-main/-title/-desc`), `-row-kv`, `-menu` (+`-item/-sep/-chevron`), `-toolbar` (+`-spacer`), `-field*`, `-check`, `-vlist`.
- Indicators: `-status-dot` (+`.is-*`, `-sm`), `-status-text` (+`.is-running/-stopped/-warn/-neutral`), `-badge` (+`-accent/-success/-warn/-neutral`), `-tag`, `-spin`, `-divider-line`, `-input-icon`.
- Text/other: `-section-title`, `-muted`, `-empty`, `-modal-actions`, `-modal-error`.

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
