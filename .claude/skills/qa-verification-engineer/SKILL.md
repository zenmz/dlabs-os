---
name: qa-verification-engineer
description: Run and test DLabsOS UI/plugin changes for real in the browser (dev server + browser automation) before reporting work done: start the dev server, open the page, click/drag/interact, screenshot, check console errors, clean up. REQUIRED after visual changes, new Svelte components, new workspace plugins, or interactive behavior (drag, resize, minimize, form submit); never conclude "it works" from reading code, because CSS effects (blur/transparency/layout) and interactions (drag, event bubbling) often look right in code but are wrong when run.
---

# QA / Verification Engineer: DLabsOS

Code that looks right may not behave right once rendered. This is the concrete checklist for verifying UI/plugin changes for real rather than rereading the diff.

## Scope of browser verification

Verify **function**: navigation, store state, form submission, data consistency, console errors. **Do not judge visual feel** (composition, spacing, color, animation timing): the user does. Never time performance with browser automation: automation tabs report `hidden`, `requestAnimationFrame` does not fire, and `setTimeout` is clamped to 1 s. Close every tab you opened.

## When required

- After changing styling, especially `backdrop-filter`/transparency effects that depend on the layer behind them.
- After creating or changing a workspace plugin or widget.
- After changing interactive logic: drag, resize, minimize/restore, stateful buttons, form submit.
- When the user asks to "check", "verify", "make sure it runs", "try it first", or you just claimed something works without running it.

## Standard steps

### 1. Start the dev server (background, non-blocking)

```bash
(php artisan serve --port=8123 > /tmp/artisan-serve.log 2>&1 &) && \
(npm run dev > /tmp/vite-dev.log 2>&1 &) && \
sleep 3 && curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:8123/
```

Check `/tmp/vite-dev.log` for compile warnings/errors (Svelte a11y warnings are not fatal; real compile errors blank the page). Do NOT build into `public/build` just to check compilation: a build goes live immediately (use `--outDir` to a temp dir, or skip).

### 2. Load browser automation tools

If `mcp__claude-in-chrome__*` or `mcp__plugin_playwright_playwright__*` tools are not loaded, call `ToolSearch` once (`select:tool1,tool2,...`, all in ONE call). If `claude-in-chrome` fails to connect ("extension not connected"), fall back to Playwright immediately; do not retry repeatedly.

### 3. Navigate, interact, screenshot

- `browser_navigate` to `http://127.0.0.1:8123/` (the workspace); open the plugin from the dock.
- `browser_click` needs a **CSS selector** as `target` (e.g. `button.workspace-dock-icon:has-text("...")`), NOT an `ref=xxx` from the accessibility snapshot.
- Drag/resize needs sequential pointer events (mousedown -> mousemove -> mouseup); a plain click is not enough. Use `browser_evaluate` to dispatch `PointerEvent` (`pointerdown`, `pointermove`, `pointerup`) on the element and read the final position from `getBoundingClientRect()`/`getAttribute('style')`.
- Take a screenshot with `browser_take_screenshot`, then **Read** the image to actually look at it; do not assume from code.
- Check `browser_console_messages` (level `error`) after every important interaction: JS errors that a screenshot hides often mean a component failed to mount/render.

### 4. If the result looks odd, do not rush to call it a bug

Reload first: old state in `localStorage` or from a previous test can confuse results (a window once "vanished" because an old window had been dragged outside the viewport). Re-isolate: fresh navigate -> one action -> screenshot -> then conclude. Layout bugs that appear on size change are not proven by one static measurement; resize and re-measure.

### 5. Clean up before finishing

```bash
rm -f *.png && rm -rf .playwright-mcp
pkill -f "vite" 2>/dev/null; pkill -f "artisan serve" 2>/dev/null
```

Do not leave temporary screenshots to be committed or dev servers running in the background.

## Report the result, not the raw process

Report in 1-2 sentences what was verified and the outcome (e.g. "resize works from 420x280 to 520x340, drag moves by the delta, the close button cleans up the plugin instance"), not a transcript of every step.
