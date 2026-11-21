# `@dlabsos/ui` Components

Props and behaviors of the barrel `resources/js/kernel/components/ui/index.js` (folders `primitives/`, `layout/`, `brand/`, `feedback/`). Rules and tokens: [`30-design-system.md`](30-design-system.md). "scoped" = scoped Svelte style; "utility" = backed by a `.dlabsos-*` atom.

## `primitives/` — form controls

| Component | Contract |
|---|---|
| `Button` | `variant`/`size`/`icon`/`loading`/`disabled`/`wrap`/`pressed` (toggle, `aria-pressed`)/`as`. `as="span"` is **required** in DropdownMenu/Popover `trigger` slots. Default `white-space: nowrap; flex-shrink: 0`. |
| `ButtonGroup`, `PickerButton` | Squared adjacent radii; context picker (dot/icon + label + badge + chevron). |
| `Input` / `Textarea` / `Select` | Over native elements; add binding/`invalid`/`size`. `Input bind:el`; `Input.icon` = search pill; `variant="bare"` = frameless in-place title. |
| `PinInput` | `length`/`masked`/`invalid`/`size`; event `complete`. |
| `Checkbox`, `Radio`, `Toggle`, `Slider`, `Stepper`, `Field`, `Icon`, `Rating`, `ColorPicker`, `DatePicker`, `DateRangePicker`, `FileDropzone` (event `files`) | Thin wrappers; `Field` = label+hint+error. |
| `SegmentedControl` | `bind:value`; `change` only on user selection; options `{value,label,icon?,iconOnly?}`. |
| `CodeEditor` | [`32-code-editor.md`](32-code-editor.md). |
| `RichTextEditor`, `Combobox` | Tiptap; bits-ui. |
| `MediaPlayer` | plyr, lazy; `kind` video\|audio, `variant="voice"`, `preload`, `poster`, events `play`/`ended`/`error`; native element usable before plyr loads; icon sprite from bundle. |

## `layout/`

| Component | Contract |
|---|---|
| `Split`, `Content` (`flush` = no padding/own scroll; children such as `<Stack fill scroll>` own height and scrolling), `SettingsList` (`List`), `Row` (slots `badges`/`trailing`), `NavItem`, `Toolbar` (slot `end`), `Divider`, `Accordion`, `Breadcrumb`, `Pagination` (`bind:page`), `PropertyGrid`, `SplitPane`, `ToolWindow`, `Wizard`, `Grid`/`GridItem`, `Stack` (`fill` = take the remaining space of the parent, `scroll` = overflow auto, `pad` = token index or CSS padding; all default off), `Carousel`, `DockPanel`, `Kanban`, `FloatingPanel`, `DockLayout`, `Menu` (event `select`; items `header`/`checked`/`selected`) | Simple containers/primitives. |
| `Calendar` | Month view. `events` `{date,label,variant?}`, `bind:year`/`month`, `weekStart` (0 = Sunday), `maxEvents` (rest as "+n"), `today` (ISO date in the consumer's display zone), `locale` (default UI locale; names from `Intl`). A cell click emits `selectDay` (ISO date); a chip click emits only `selectEvent` (the event). |
| `Scheduler` | Day/week hour grid. Columns `days` (labels) or `dates` (ISO, labels from `Intl` in `locale`, default UI locale); `startHour`/`endHour` (default 7/20). `events` `{day\|date,start,end,label,variant?,readonly?}` (decimal hours; overlaps share the column via `kernel/lib/calendarLayout.js`); `allDayEvents` `{day\|date,span?,label,variant?}`; `workHours` (one `{start,end}` or one per column, `null` = off); `now` `{day\|date,hour}`; `initialScrollHour`; `fill`; `editable` + `snapMinutes` (default 15). Events: `selectEvent` (event), `selectSlot {day,date,start,end\|null}` (`end` only after a drag), `moveEvent {event,day,date,start,end}`, `resizeEvent {event,end}`; move/resize fire only when the snapped result changed; Escape cancels a drag. Times are in the consumer's display zone; the component does no zone math. Known limit: empty slots are pointer-only (no keyboard slot selection). |
| `Sidebar` | `key`/`resizable`/`min`/`max` ([width](30-design-system.md#sidebar-width)). |
| `Card` | header/body/footer, `flush`, `clickable`, `selected`. |
| `Tabs` | `bind:active`; `variant` `underline`\|`pills`\|`document`; items `icon`/`badge`/`closable`/`dirty`/`iconColor`/`title`. `document` = editor tabs: event `close` (the consumer removes the tab), `closeOnMiddleClick`, `reorderable` + `reorder` `{order,from,to}`, `contextmenu`, slots `tabActions`/`end`/`trailing`, ←/→/Home/End. |
| `Table` | Native `<table>` + `columns`/`rows`, slot `cell`; `rowKey`, `rowClass(row,i)` (`is-selected`/`is-active`/`is-muted`), `interactiveRows` + `rowclick`/`rowdblclick` (clicks from button/input/select/a ignored), slots `empty`/`row`, `sticky` + `maxHeight`. |
| `DataGrid` | Sortable, sticky, resizable. Columns `width`/`title`/`cellClass`/`sortValue`/`compare`; `rowKey`/`rowClass`/`interactiveRows`/`nullsLast`/`tieBreak`; `bind:sortKey`/`sortDir` + `sortchange`. Strings sort by numeric `localeCompare`; null/empty always last (`nullsLast=true`); logic shared with `DataGridVirtual` via `kernel/lib/sortRows.js`. |
| `TreeView` | `idKey`/`getId`; lazy `getChildren` (sync/Promise) with `bind:childrenCache`/`loadingIds`; `hasChildren`; `bind:expanded`; `defaultExpanded`; `toggleOnSelect`; events `select`/`activate`/`expandchange`; slots `icon`/`label`/`actions`/`trailing`/`loading`/`empty`; keyboard + ARIA `tree`. |
| `VirtualList` | `@tanstack/svelte-virtual`; fixed `estimateSize`, or `dynamic`; `getKey`; `anchor="end"` (transcripts; **requires** `getKey`); `initialIndex` (applied once: wrap in `{#key}` when the list is replaced); `lanes`/`gap`; `bare`; events `reachstart`/`reachend` (`reachThreshold`, once per zone entry); methods `scrollToIndex(i, opts)`/`scrollToEnd()`. |
| `DataGridVirtual` | DataGrid + virtualization. |
| `ListBox` | `items` or `groups` `[{key,label,total?,truncated?,items}]`; `bind:activeIndex`; `getId`; `keyTarget` gets ↑/↓/Enter while focus stays in the input; event `activate` `{item,index}`; slots `item`/`groupHeader`/`empty`; Esc not captured. |
| `ListItem` | `title`/`description`/`meta`/`icon`/`selected`/`active`/`unread`/`disabled`/`truncate` (one-line ellipsis title + description, fixed row height; default off); slots `trailing`/`actions`; `highlight` via `splitHighlight(text, query)` (`kernel/lib/highlight.js`, no `{@html}`). |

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
