# Runes-Store Reactivity in Legacy-Mode Svelte Components

Rules for consuming runes stores (`*.svelte.js`, context) from legacy-syntax components (`export let`, `$:`). Read when a screen ignores store changes. Judge by the compiled output (`compile(src, { generate: 'client' })`), not the source.

| # | Pattern | Result | Why |
|---|---|---|---|
| 1 | Store from context/import read in a `$:` block | **Frozen** | `$.legacy_pre_effect(deps, body)` deps hold only locals/props; a `getContext()`/import handle never enters them |
| 2 | Store passed as a **prop** (`getChat={() => chat}`), read in `$:` or template | **Safe** | prop access is wrapped in `$.deep_read_state(handle())` |
| 3 | Template reads | Plain property reads (`chat.messages`) are tracked; **function calls** with local-state args (`chat.blobStatus(m.file)` in `{#each}`) are wrapped in `$.untrack` → frozen |

```js
const chat = getContext('chat');
$: unread = chat.unreadCount;      // FROZEN (1)
```
```svelte
<Child getChat={() => chat} />      <!-- Child: export let getChat; $: unread = getChat().unreadCount;  SAFE (2) -->
```

Patterns 1 and 3 fail silently: state is right, the screen never catches up.

## Guard

`resources/js/__tests__/svelte-store-reaktivitas.test.js` (in `test:js`) compiles each `.svelte` that may hold a store (calls `use*()` or imports `*.svelte.js`) and flags `$.untrack(() => handle.x)` with a bare `handle`, and `$.legacy_pre_effect` bodies touching a handle absent from `deps`. Fix: move the component to runes (`$props()`/`$derived()`/`$effect()`, `bind:` targets as `$state()`). Deliberate exceptions: `// svelte-legacy-store-ok: <reason>`.

## Effects writing back their own state

In `$effect()`, wrap calls to functions that read-write the same state with `untrack()` from `svelte`, or the effect loops (seen: a request every ~30 ms).

## Proving a fix at runtime

Open the window/component **first**, then change the data (DB or another action), then trigger the reload from the open UI: the value must change **without remount**. Opening after the data is correct proves nothing (mount recomputes from scratch).
