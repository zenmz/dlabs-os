# DChat: unread counts survive a reload

Status 2026-11-23: built and pushed (`824ae44`). Checked in the browser on `127.0.0.1:5758`: after two reloads the Boss DLabs conversation shows 1 unread (the 2026-11-22 15.02 WIB message) and the Unread tab shows 1; no console errors. Built as planned: `readByMe` in `crdtHistory` (+ history test), `restoreUnread()` after `joinAndLoad` in `stores/conversations.svelte.js`.

## 1. Request

Found while analysing O3 on 2026-11-23; the owner asked to analyse it ("lanjut analisa unread hilang saat reload"). After a page reload the Unread tab and the per-conversation unread badge are empty, even when messages were never opened. Messages that arrived while the browser was closed never count as unread at all.

## 2. Cause (from the code)

- `convMeta[topic].unread` lives only in memory (`stores/conversations.svelte.js:39`); nothing persists or rebuilds it.
- It only grows on live messages (`applyMsg`, `touchMeta(topic, msg, !seen, …)`).
- At boot `joinAllKnown()` calls `touchMeta(c.topic, last)` without `incUnread`, so every conversation starts at 0 (`stores/conversations.svelte.js:794-801`).

## 3. Data check (read-only, local daemon, 2026-11-23)

The doc already holds what is needed: the owner's own `read` receipts (`receipt:{me}:{author}:{ts}` = `read`, cumulative per author). Counting others' messages newer than the owner's last `read` per author:

| Topic | Messages from others | Unread by receipts |
|---|---|---|
| 5bce6221 | 28 | 0 |
| 89da1a6f | 4 | 0 |
| 91e94535 | 3 | 0 |
| b26ea434 | 15 | 1 (2026-11-22 15.02 WIB, last read 2026-11-19 16.33 WIB) |
| a0058152, f6426d59 | 0 | 0 |

Receipt values are plain strings (`read`), not JSON.

## 4. Plan

1. `service.js` `crdtHistory`: collect the owner's `read` receipts into a per-author watermark and mark each message from others `readByMe = ts <= watermark[author]`. Test in `lib/__tests__/history.test.js`.
2. `stores/conversations.svelte.js`: after `joinAndLoad` folds the history, set `unread` to the count of messages from others that are not system lines, not deleted and not `readByMe`; `mentioned` when one of them mentions the owner. The doc is the source of truth, so the count replaces whatever is in memory. A conversation open and focused at that moment stays at 0 (the existing `open()`/`flushRead()` path writes the receipt).
3. Scenario `unread-bertahan-reload` in `dchat-test-scenarios.yml`; one line in `10-messaging.md` §Receipts.

Test: receive two messages with DChat closed (or another conversation open), reload: the badge shows 2 and the Unread tab lists the conversation; open it, reload: 0.

## 5. Limits

- A `read` receipt that failed to write (best-effort, no retry) shows the message as unread again after a reload. That is the honest state.
- Conversations from before read receipts existed would count every old message from others; the local data shows none.
- Messages folded while the browser was closed still get no `delivered` receipt at boot; separate (relates to O5).

Not in this plan: O3 (deferred: 6 docs, 167 entries, about 2 ms per doc; revisit past about 5,000 entries in one conversation or a DChat boot over 1 second).
