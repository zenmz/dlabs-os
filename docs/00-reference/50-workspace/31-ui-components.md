# `@dlabsos/ui` Components

Props and behaviors of the barrel `resources/js/kernel/components/ui/index.js` (folders `primitives/`, `layout/`, `brand/`, `feedback/`). Rules and tokens: [`30-design-system.md`](30-design-system.md). "scoped" = scoped Svelte style; "utility" = backed by a `.dlabsos-*` atom.

## `primitives/` — form controls

| Component | Contract |
|---|---|
| `Button` | `variant`/`size`/`icon`/`loading`/`disabled`/`wrap`/`pressed` (toggle, `aria-pressed`)/`as`. `as="span"` is **required** in DropdownMenu/Popover `trigger` slots. Default `white-space: nowrap; flex-shrink: 0`. |
| `ButtonGroup`, `PickerButton` | Squared adjacent radii; `variant="capsule"` = rounded toolbar pill of borderless icon `Button`s (`separated` = hairlines between; the `PageHeader` back/forward pill is one); context picker (dot/icon + label + badge + chevron). |
| `Input` / `Textarea` / `Select` | Over native elements; add binding/`invalid`/`size`. `Input bind:el`; `Input.icon` = search pill; `variant="bare"` = frameless in-place title; `variant="pill"` = rounded filled field (toolbar search). |
| `PinInput` | `length`/`masked`/`invalid`/`size`; event `complete`. |
| `Checkbox`, `Radio`, `Toggle`, `Slider`, `Stepper`, `Field`, `Icon`, `Rating`, `ColorPicker`, `DatePicker`, `DateRangePicker`, `FileDropzone` (event `files`) | Thin wrappers; `Field` = label+hint+error. Checkbox/radio/range are drawn by the native baseline (same look on every OS) and keep their checked fill while focused (keyboard focus adds a blue ring); `Checkbox` passes extra attributes such as `aria-label` to its input; `Slider` sets `--dlabsos-range-pct` so the track fills up to the knob (a bare `<input type=range>` gets the fill in Firefox only). |
| `SegmentedControl` | `bind:value`; `change` only on user selection; options `{value,label,icon?,iconOnly?}`. |
| `CodeEditor` | [`32-code-editor.md`](32-code-editor.md). |
| `RichTextEditor` | Tiptap. |
| `Combobox` | Themed alternative to `Select` (bits-ui Popover + Command): a trigger button shows the selected label, the list floats in the menu material. `options` `string[]\|{value,label}[]`, `bind:value` (keeps the option's own value type, like a bound `<select>`), `placeholder`, `size`, `disabled`, `invalid`, `id`, extra attributes on the trigger (`aria-label`). `searchable` (default `true`) adds a search box that filters on the label, not the value; use `searchable={false}` for short fixed lists such as statuses. Event `change` carries the value in `detail` (not `e.target.value` as `Select` does) and fires only when the choice changes. To let the user clear a choice, include an option whose value is `''`. |
| `MediaPlayer` | plyr, lazy; `kind` video\|audio, `variant="voice"`, `preload`, `poster`, events `play`/`ended`/`error`; native element usable before plyr loads; icon sprite from bundle. |

## `layout/`

| Component | Contract |
|---|---|
| `Split`, `Content` (`flush` = no padding/own scroll; children such as `<Stack fill scroll>` own height and scrolling), `SettingsList` (`List`), `Row` (slots `badges`/`trailing`), `NavItem`, `Toolbar` (slot `end`), `Divider`, `Accordion`, `Breadcrumb`, `Pagination` (`bind:page`), `PropertyGrid`, `SplitPane`, `ToolWindow`, `Wizard`, `Grid`/`GridItem`, `Stack` (`fill` = take the remaining space of the parent, `scroll` = overflow auto, `pad` = token index or CSS padding; all default off), `Carousel`, `DockPanel`, `Kanban`, `FloatingPanel`, `DockLayout`, `Menu` (event `select`; items `header`/`checked`/`selected`) | Simple containers/primitives. |
| `Calendar` | Month view. `events` `{date,label,variant?}`, `bind:year`/`month`, `weekStart` (0 = Sunday), `maxEvents` (rest as "+n"), `today` (ISO date in the consumer's display zone), `locale` (default UI locale; names from `Intl`). A cell click emits `selectDay` (ISO date); a chip click emits only `selectEvent` (the event). |
| `Scheduler` | Day/week hour grid. Columns `days` (labels) or `dates` (ISO, labels from `Intl` in `locale`, default UI locale); `startHour`/`endHour` (default 7/20). `events` `{day\|date,start,end,label,variant?,readonly?}` (decimal hours; overlaps share the column via `kernel/lib/calendarLayout.js`); `allDayEvents` `{day\|date,span?,label,variant?}`; `workHours` (one `{start,end}` or one per column, `null` = off); `now` `{day\|date,hour}`; `initialScrollHour`; `fill`; `editable` + `snapMinutes` (default 15). Events: `selectEvent` (event), `selectSlot {day,date,start,end\|null}` (`end` only after a drag), `moveEvent {event,day,date,start,end}`, `resizeEvent {event,end}`; move/resize fire only when the snapped result changed; Escape cancels a drag. Times are in the consumer's display zone; the component does no zone math. Known limit: empty slots are pointer-only (no keyboard slot selection). |
| `Sidebar` | `key`/`resizable`/`min`/`max` ([width](30-design-system.md#sidebar-width)); slot `actions` = icon buttons at the right end of its top strip; `collapsed` (bindable) hides it and its handle, and a folded leading sidebar hands the traffic-light room to the next column ([anatomy](30-design-system.md#standard-window-anatomy)). |
| `ListPane` | Middle column of a three-pane window: bar-height header (`title`, `subtitle`, slots `leading`/`actions`) that drags the window, its own scroller for `ListSection`s; `key`/`resizable`/`min` (200)/`max` (520) persist the width like `Sidebar`. |
| `ListSection` | Group of `ListItem`s with a sticky `title` heading (glass band) and inset hairlines between items. |
| `PageHeader` | Sticky glass band at the top of `<Content>` ([anatomy](30-design-system.md#standard-window-anatomy)): back/forward pill + bold `title` (or slot), slot `actions`. `canBack`/`canForward` enable the buttons (drive them from `createNavHistory`), events `back`/`forward`; `nav={false}` hides the pill; `align="center"` centres the title on the window; `level` (default 2) sets the heading level. |
| `Card` | header/body/footer, `flush`, `clickable`, `selected`. |
| `Tabs` | `bind:active`; `variant` `underline`\|`pills`\|`document`; items `icon`/`badge`/`closable`/`dirty`/`iconColor`/`title`. `document` = editor tabs: event `close` (the consumer removes the tab), `closeOnMiddleClick`, `reorderable` + `reorder` `{order,from,to}`, `contextmenu`, slots `tabActions`/`end`/`trailing`, ←/→/Home/End. |
| `Table` | Native `<table>` + `columns`/`rows`, slot `cell`; `rowKey`, `rowClass(row,i)` (`is-selected`/`is-active`/`is-muted`), `interactiveRows` + `rowclick`/`rowdblclick` (clicks from button/input/select/a ignored), slots `empty`/`row`, `sticky` + `maxHeight`. |
| `DataGrid` | Sortable, sticky, resizable. Columns `width`/`title`/`cellClass`/`sortValue`/`compare`; `rowKey`/`rowClass`/`interactiveRows`/`nullsLast`/`tieBreak`; `bind:sortKey`/`sortDir` + `sortchange`. Strings sort by numeric `localeCompare`; null/empty always last (`nullsLast=true`); logic shared with `DataGridVirtual` via `kernel/lib/sortRows.js`. |
| `TreeView` | `idKey`/`getId`; lazy `getChildren` (sync/Promise) with `bind:childrenCache`/`loadingIds`; `hasChildren`; `bind:expanded`; `defaultExpanded`; `toggleOnSelect`; events `select`/`activate`/`expandchange`; slots `icon`/`label`/`actions`/`trailing`/`loading`/`empty`; keyboard + ARIA `tree`. |
| `VirtualList` | `@tanstack/svelte-virtual`; fixed `estimateSize`, or `dynamic`; `getKey`; `anchor="end"` (transcripts; **requires** `getKey`); `initialIndex` (applied once: wrap in `{#key}` when the list is replaced); `lanes`/`gap`; `bare`; events `reachstart`/`reachend` (`reachThreshold`, once per zone entry); methods `scrollToIndex(i, opts)`/`scrollToEnd()`. |
| `DataGridVirtual` | DataGrid + virtualization. |
| `ListBox` | `items` or `groups` `[{key,label,total?,truncated?,items}]`; `bind:activeIndex`; `getId`; `keyTarget` gets ↑/↓/Enter while focus stays in the input; event `activate` `{item,index}`; slots `item`/`groupHeader`/`empty`; Esc not captured. |
| `ListItem` | `title`/`description`/`meta`/`icon`/`selected`/`active`/`unread`/`disabled`/`truncate` (one-line ellipsis title + description, fixed row height; default off); `tone="neutral"` = grey rounded selection without the blue bar (lists in `ListSection`); `caption` = emphasized text before the description; slots `trailing`/`actions`/`footer`; `highlight` via `splitHighlight(text, query)` (`kernel/lib/highlight.js`, no `{@html}`). |

## `brand/`

`DlabsLogo` (theme-aware wordmark, prop `height`), `BrandBackdrop` (aurora; onboarding/splash).

## `feedback/`

| Component | Contract |
|---|---|
| `Badge` | `variant` default\|accent\|success\|warn\|danger\|neutral\|count; no `size`. |
| `Tag`, `Muted` (`as`), `SectionTitle`, `StatusDot`/`StatusText` (`state`/`pulse`), `Spinner`, `ProgressBar` (`value`/`indeterminate`), `Alert`, `Kbd`, `Chip` (`removable`), `Avatar`, `Skeleton`, `CodeBlock`, `CommandPalette` (⌘K), `Timeline`, `DateSeparator` (`label`), `Tooltip`, `Popover`, `DropdownMenu` | Simple indicators/wrappers. |
| `Chart` | apexcharts, token colors, re-renders on theme change. |
| `EmptyState` | `compact` = inline `.dlabsos-empty`. |
| `Meter` | scalar + thresholds; `segments` `{value,tone,label}`. |
| `ContextMenu` | `.dlabsos-menu*`, `header`/`checked`/`selected`/`submenu`; `triggerClass` classes the slot wrapper (`display: contents` when the trigger must leave parent layout). Not the kernel `desktop/ContextMenu.svelte`. |
| `DiagramView` | [`33-diagram.md`](33-diagram.md). |
| `Thumbnail` | lazy image, fixed `ratio`, fallback `icon`/`label`, slot `overlay`, `clickable`/`selected`, event `error`; pass a thumb URL. |
| `MediaViewer` | viewerjs lightbox, lazy; `items` `[{src,thumb,alt,title}]`, `bind:open`/`bind:index`, `close`; styled via `:global(.dlabsos-mediaviewer …)` (overlay mounts on `body`). |
| `MessageBubble` | `direction` in\|out, `sender`/`showSender`, `quote` `{sender,text}`, `time`, `status` sent\|delivered\|read, `query`, `highlight`; default slot = attachments, slot `text`. |
| `DocumentPreview` | docx/spreadsheet/text; `src` or `data` ArrayBuffer, `kind` or from `filename`; libs lazy; sheet HTML sanitized by DOMPurify; event `error`. |

## Dialogs (Header, Content, Footer)

Plugins/widgets never render `<Modal>` or build overlays directly; they call `ctx.ui.confirm(...)` or `ctx.ui.dialog(...)`, which `DialogHost.svelte` renders inside `Modal` ([kernel](00-desktop-kernel.md#dialogs-and-confirmation-ctxui)).

### Anatomy (`chrome: true`, default)

Every standard dialog is a vertical flex column (`max-height: 85vh`) composed from `@dlabsos/ui` (`DialogHeader`, `DialogContent`, `DialogFooter`) inside `Modal`:

```
Modal (.dlabsos-modal, padding: var(--dlabsos-space-5))
├─ DialogHeader                     flex-shrink: 0; pinned at top
│  ├─ h2.dlabsos-modal-title        --dlabsos-fs-lg / --dlabsos-fw-bold
│  ├─ p.dlabsos-modal-subtitle      optional, --dlabsos-fs-sm / --dlabsos-text-muted
│  └─ Button (icon="x", iconOnly, round, ghost)   shown when dismissible !== false
├─ DialogContent                    flex: 1 1 auto; min-height: 0; overflow-y: auto
│  └─ <svelte:component ... />      plugin body (fields, Stack, alerts, .dlabsos-modal-error)
└─ DialogFooter                     flex-shrink: 0; pinned at bottom (via `actions` prop)
```

### Header (`DialogHeader`)

- Driven by `ctx.ui.dialog({ title, subtitle, dismissible })` — plugins do **not** render a duplicate `<h2>` or close button inside the body when `chrome: true`.
- Props: `title`, `subtitle`, `dismissible` (default `false`; `DialogHost` passes `entry.dismissible !== false`), `level` (default `2`). Slots: `leading`, `actions`, default (replaces `title` when omitted). Emits `close`.
- `title` uses `--dlabsos-fs-lg` bold; `subtitle` uses `--dlabsos-fs-sm` muted (`margin-top: var(--dlabsos-space-1)`). Bottom spacing is `var(--dlabsos-space-4)` before `DialogContent`.

### Content (`DialogContent`)

- `DialogContent` (`.dlabsos-modal-body`) is the **sole vertical scroller** (`flex: 1 1 auto; min-height: 0; min-width: 0; overflow-y: auto; overflow-x: hidden;`) with `gap: var(--dlabsos-space-3)` (configurable via `gap` prop).
- Focus-ring safety: applies `margin: calc(-1 * var(--dlabsos-space-1)) calc(-1 * var(--dlabsos-space-2))` and matching `padding` so 3 px focus rings (`box-shadow`) on `Input`/`Textarea`/`Select`/`Button` are never clipped while staying flush with header and footer. Pass `flush` to opt out for edge-to-edge tables/lists.
- **Width & overflow rules for plugin bodies:**
  - **Never** set `min-width` larger than the modal on a body root (e.g., `min-width: 26rem` inside a default `26rem` modal overflows its `2rem` horizontal padding and clips inputs/buttons). Use `min-width: 0; width: 100%;` on flex/grid children.
  - Size the modal from the caller via `size`: `'sm'` (`22rem`), `'md'` (`26rem`, default), `'lg'` / `wide: true` (`min(52rem, calc(100vw - 3rem))`), `'xl'` (`min(68rem, calc(100vw - 3rem))`), `'full'`, or explicit `width`.
  - **Never** wrap the body in `<form>` when `chrome: true` — `Modal` is already `<form>`. Nested `<form>` tags are invalid HTML.
  - Inline validation/submit errors use `<p class="dlabsos-modal-error">{error}</p>`.

### Footer (`DialogFooter`)

- **Preferred:** pass `actions: [{ label, variant, disabled?, submit?, onClick(close) }]` to `ctx.ui.dialog(...)`. `DialogHost` renders them in `<DialogFooter>` **outside** `DialogContent`, keeping actions pinned when content scrolls.
- **Custom footer in body** (when disabled/loading state is reactive inside the component): use `<DialogFooter>` (or `<div class="dlabsos-modal-actions">`) at the bottom of the body, with `<Button>` from `@dlabsos/ui` (`type="button"` for cancel/secondary, `type="submit"` with `on:click={submit}` for the primary action).
- Props: `align="end" | "between"`; `leading` slot places helper text/secondary action on the left.
- `.dlabsos-modal-actions` contract: `flex-shrink: 0; display: flex; align-items: center; justify-content: flex-end; flex-wrap: wrap; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-4);`. Secondary/cancel goes first (left), primary/danger goes last (right).

### Custom chrome (`chrome: false`)

- `Modal` uses `bare` (no background, border, or padding). The component supplies `.dlabsos-dialog-frame` (`display: flex; flex-direction: column; max-height: 85vh`) and composes `<DialogHeader>`, `<DialogContent>`, and `<DialogFooter>` directly from `@dlabsos/ui`, calling `close(value)`.
- If the component has its own `<form>` or multiple `<form>`s, keep `chrome: false` (which sets `formShell = false` on `Modal`).
