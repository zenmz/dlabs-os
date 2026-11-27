# `CodeEditor` Contract

Props, methods, and behavior of `CodeEditor` (CodeMirror 6) and `kernel/lib/codeEditor.js`. Other components: [`31-ui-components.md`](31-ui-components.md).

CodeMirror modules, language packs, and `@codemirror/lint` load via `import()` on first use (cached, shared), outside the boot chunk. `mermaid`/`dbml` tokenizer state holds primitives only (CodeMirror copies it per line).

| Part | Contract |
|---|---|
| `value` | `bind:value`. An external value differing from the editor content replaces the whole document (cursor lost); typing does not. Comparison is normalized (`\r\n`/`\r` → `\n`), so CRLF files emit no false `change`; `change` sends `\n`. |
| `language` | `php`, `javascript` (`js`), `typescript` (`ts`), `json`, `yaml` (`yml`), `markdown` (`md`), `mermaid` (`mmd`), `dbml`; else plain. `markdown`/`mermaid`/`dbml` highlight from `--dlabsos-*` tokens; `markdown` also highlights fenced mermaid/dbml/javascript/json/yaml/php. `mermaid`/`dbml` are light stream tokenizers (highlight only; syntax errors come from `renderDiagramSvg` via `diagnostics`). |
| `readonly` / `readOnly` | Same; `readOnly` wins. |
| `lineWrapping`, `fill` | `fill` fills the parent height (parent needs a height). |
| `ariaLabel` | Label of `.cm-content` via `t()`; empty = catalog `codeEditor.label`. |
| `diagnostics` | `null` = no lint/gutter. Array of `{ line, column?, endLine?, endColumn?, severity?, message, source? }` (1-based, UTF-16 units, `endColumn` exclusive). No `column` = whole line; only `column` = one grapheme; `endLine` without `endColumn` = to line end. Out-of-range clamps; items without `line` dropped; `severity` not `error`/`warning`/`info` → `error`. Updates **must be a new array** (`===` to the last applied is skipped). Sent as a state effect (cursor/selection/undo untouched). Pure fns `mapDiagnostics(doc, items)`/`positionOf(doc, line, column)`. |
| `revealLine(line, column?)` | Via `bind:this`: cursor there, centered, focused. Queued before ready. |
| `completions` | `null` or `{ trigger, source, debounceMs? }` (below). |
| `insertText(text, { select? })` | Inserts at each cursor/selection (`\n` normalized), scrolls, focuses; `select: true` selects it. No-op when `readonly`. Queued before ready (lands at offset 0, before queued `revealLine`). |
| `getSelection()` | `{ from, to, text }` (UTF-16 offsets) or `null` before ready. |
| `extensions` | Extra CodeMirror extensions appended after the built-in theme, e.g. a package's `syntaxHighlighting(HighlightStyle.define(…))`, which replaces the default style for languages not styled from `--dlabsos-*` tokens. Import from the same `@codemirror/*` packages the kernel uses. Pass a stable reference: a new array reconfigures the editor. |
| Event `change` | `detail` = latest content, including external `value` replacement. |

## `completions`

- `trigger`: RegExp on the line text **before the cursor** (max 500 chars; wrapped in `(?:…)$`; flags `g`/`y` dropped), e.g. `/\[\[([^\]\n]*)$/`. Query = first filled capture group (none = whole match). Must be linear (no `(a+)+`); it runs every keystroke. A string = literal prefix (`'@'`: `@nam` → query `nam`).
- `source(query, { signal })` → Promise of `{ label, detail?, insert?, kind? }[]`. **Pass `signal` to `fetch`/`ctx.api`.** Max 200 items; `label`/`detail` cut to 200 chars, control chars (`\p{Cc}`) and bidi overrides (U+202A–202E, U+2066–2069) stripped. Rendered as text; `kind` → class `cm-completionIcon-{kind}` (`[A-Za-z][\w-]*`).
- `debounceMs` default `120` (clamped 50–2000).
- A chosen item **replaces the whole trigger match** with `insert` (empty = `label`). Write `insert` **with its closer** (`[[Note A]]`): auto-close brackets are swallowed when the closer after the cursor (`)]}>"'` + backtick only) equals the suffix of `insert`.
- No editor-side filtering/sorting (`filter: false`). A new query aborts the previous (`AbortController`); stale results dropped; `source` errors swallowed.
- Config is re-read per query, so a new object each render does not reconfigure; only `null` ⇄ object swaps the Compartment.
- Pure functions in `kernel/lib/codeEditor.js`: `compileTrigger`, `matchTrigger`, `toCompletionOptions`, `cleanText`, `closerOverlap`, `swallowingApply`, `createQueryRunner`, `createCompletionSource`.
