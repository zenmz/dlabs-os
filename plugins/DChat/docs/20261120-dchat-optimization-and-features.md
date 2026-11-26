# DChat optimization and feature analysis

Date: 2026-11-20. Read to see which DChat optimizations and features are done, open, or waiting on a decision.

Status as of 2026-11-24: F5 (search across conversations) is built; see `20261123-dchat-search-all-conversations.md`. O5 is built: `delivered` receipts are collected for 50 ms and written with `putMany`, same keys. F6 already exists (paste or pick a QR image; no camera). F7 needs its own plan. The queued status reads "Saved, will be sent when X is online" in 1:1.

Status as of 2026-11-23: F2 (delete for everyone) and F4 (forward) are built and pushed (`10acfe2`); plans in `20261123-dchat-delete-for-everyone.md` and `20261123-dchat-forward-message.md`. O3 is deferred: the owner's node has 6 docs and 167 entries, one doc loads in about 2 ms; revisit past about 5,000 entries in one conversation or a DChat boot over 1 second. Groups need their full history at boot anyway (membership, admins, key rotation). Unread counts lost on reload, found during the O3 analysis, are fixed separately (`20261123-dchat-unread-after-reload.md`).

Status as of 2026-11-20: O1, O2, O4, O6, F3, and N3 are implemented and pushed to `main` (`2ced5b8`, `d09c20e`). F1 and F9 were built as part of the group chat work (`0b1457f`); see `20261120-dchat-group-chat-analysis.md`. The group chat work was tested by the owner on 2026-11-23, OK. The rest is analysis only; details in §6.

Sources: code in `frontend/stores/conversations.svelte.js`, `frontend/service.js`, `frontend/stores/presence.svelte.js`, `frontend/stores/view.svelte.js`, and the findings register `20261119-temuan-awal-dchat.yml`. No new browser measurements; the load figures below are estimated from the code shape.

## 1. Still open from the previous session

| Item | State |
|---|---|
| Mac → Windows call stuck on "Connecting…" | Late ICE candidate fix landed (`9ca2d8c`). Needs two-way testing. TURN is held until reviewed. |
| Auto-scroll on incoming message | Fixed; tested by the owner on 2026-11-23, OK. |
| Document preview (pdf/docx/xlsx/text) | Fixed; tested by the owner on 2026-11-23, OK. |
| Status text for queued messages | Proposal: "Saved, will be sent when X is online". Unanswered. |

## 2. Optimizations

Each conversation's full history lives in memory and every event mutates that array. Rendering is already capped at 60 messages (`lib/window.js`). Per-event work is not capped and grows with history length.

### O1. Every incoming message re-sorts and copies the whole history (high priority)

`applyMsg()` finds the old message with `list.find` (linear), then `list.push` + `list.sort` on the whole array, then `bump()` copies it to `messages = [...list]`. Reactions, receipts, and status updates also call `bump()`.

Normally unnoticeable. The cost shows in **catch-up sync**: when a peer returns online, hundreds of `msg:`/`react:`/`receipt:` events arrive back to back. For a 2,000-message thread each event is one sort plus one 2,000-element copy, and each copy recomputes `threadRows()`. Total cost is quadratic in event count.

Fix direction:
- Per-topic `Map` keyed `author:ts` for O(1) message lookup.
- Insert at the right position (binary search) instead of push + sort. The common case (newest message) is a plain append.
- Coalesce `bump()` into one microtask: many events in one tick produce one copy.

### O2. `onResync()` compares each message against the whole list

Each history message does `list.some(...)` over the full list: O(n×m) per topic, and topics run sequentially. The O1 index fixes this directly.

### O3. Boot loads the full history of every conversation at once

`joinAllKnown()` runs `crdtHistory()` for **all** conversations via `Promise.all` with no parallelism limit. Each call fetches all doc entries and folds them, though the sidebar only needs the last message and unread count. `surfaceOfflineDocs()` also fetches the full history of each unknown doc just to learn who wrote it.

Fix direction, cheapest first:
1. Limit parallelism (e.g. 4 at a time), top sidebar conversations first.
2. Still join everything (so messages arrive), but load full history only when a conversation is opened. The sidebar uses a summary.
3. A per-topic summary needs kernel support that stays domain-blind, e.g. `entries({prefix})` or keys without values. Needs discussion with the kernel owner.

### O4. `touchMeta()` copies all of `convMeta` per message

Each incoming message creates a new `convMeta` object, then `convList` is re-derived and re-sorted. During catch-up the sidebar recomputes hundreds of times. Fixed by the O1 batching.

### O5. `delivered` receipts are sent one per message

Each message from others that is not currently viewed triggers its own `svc.markDelivered()`. A 300-message catch-up means 300 daemon requests and 300 `receipt:` keys in the doc. `read` is already cumulative (one per author); `delivered` is not.

The wire contract matches `delivered` on exact `server_ts`, so making it cumulative affects other peers. Safe option: keep per-message receipts but send them in batches from the frontend. First check whether the daemon can write several keys at once.

### O6. Own messages are matched by text (small bug)

`applyMsg()` matches an optimistic message to the daemon echo by **text**. Sending the same text twice in a row ("ok", "ok") can pair the second echo with the wrong message. Safer to match on the `server_ts` returned by `svc.send()`.

## 3. Missing features

"Wire change" means touching the doc contract used by other peers, so it needs a backward-compatibility design.

| # | Feature | Current state | Wire change? |
|---|---|---|---|
| F1 | Send file, photo, voice in **groups** | `sendFile`/`sendVoice` return early unless 1:1. Groups are text only. | Light: bytes go to each member; the `file` metadata in the group doc is already usable. |
| F2 | Delete message for everyone | `onChange` deliberately ignores `msg:` deletions. | Yes: a `deleted` marker in the message value; old peers keep showing the old text. |
| F3 | Per-conversation draft | One draft for all, cleared on conversation switch. Unsent typing is lost. | No, frontend only. |
| F4 | Forward message/file | None. | No, resend as a new message. |
| F5 | Cross-conversation search | Search covers only the open thread. | No. Related to O3. |
| F6 | Add contact via QR | README notes it is missing. A 64-hex endpoint_id is tedious to type. | No. |
| F7 | Profile photo | Deferred in the 2026-11-19 findings; touches the kernel contact directory. | Yes, in the contact directory. |
| F8 | "Typing" indicator | None. Must not go through the doc (it would become permanent history). | Needs an ephemeral signal channel; check what `ctx.p2p` offers. |
| F9 | Group call | Calls are 1:1 only, still beta. | Yes. Wait for stable 1:1 calls and the TURN decision. |

## 4. Workspace owner notes (2026-11-20)

Six proposals from the workspace owner, matched against existing code.

| # | Proposal | Already in code | Missing |
|---|---|---|---|
| N1 | AI chat widget connected to DProject, so the AI can read and fill DProject data | The `AiChat` widget already uses MCP. Available tools: core tools in `app/Mcp/Tools/` (desktop, P2P, workflow, and `Task*` for the `WorkspaceTask` to-do list) plus the widget's own (`AskPeerAgent`, `GetDesktopContext`, `Recall`). | DProject exposes no MCP tools. Direction: DProject registers its own tools (project list, create/update task, fill progress) through the registry, since the core must not depend on packages. Work lives in the DProject repo and the AiChat widget, not DChat. |
| N2 | Screen share and video conference | 1:1 screen share **exists** (beta): `CallPanel` has a `screen` mode via `getDisplayMedia`. 1:1 video call exists too. | Video conference (more than two people) is missing, same as F9. A WebRTC mesh suffices for 3–4 people; beyond that a media server (SFU) is needed, which conflicts with the serverless direction. Needs a participant-limit decision. Depends on stable 1:1 calls and the TURN decision. |
| N3 | During a call or conference the chat page cannot be seen | Confirmed in code: `CallPanel` is `position: absolute; inset: 0` over the chat area, covering the whole thread. PiP (`PipCall`) exists but only appears when the DChat window loses focus. | Direction: a "minimize" button on the call panel that moves video to PiP (or a side panel) while the window stays active, so the user can read and reply during a call. Frontend only, no wire change. Cheapest of the six. |
| N4 | AI assistant to help reply to chats | **AI delegate** exists ("reply while I am away", `identity.delegateEnabled`, messages tagged `origin: ai_proxy`). It replies automatically on the user's behalf. | No **suggested reply** mode: the AI drafts into the composer and the user decides to send. Can reuse the delegate's AI path. First check how the delegate calls the AI and whether encrypted conversation content may be sent to an AI provider. |
| N5 | Meet scheduling: create a meeting schedule including … | None. | The original note is cut off at "including" and needs completing. A sensible shape: a meet invite card (title, time, participants) sent as a 1:1/group message; the card pattern (`lib/card.js`) and group invites already exist, so no new protocol. Reminder before start, then a "Join" button opens the call. |
| N6 | Remote desktop / remote DLabsOS | None. Screen share is one-way (view only). | Two levels: (a) remote **OS desktop**, sending mouse/keyboard input, needs a native agent on the target because browsers cannot control the OS; (b) remote **DLabsOS**, opening another node's DLabsOS desktop over P2P, closer to the current architecture. Both involve permissions and security, so an architecture decision is needed before design. |

## 5. Recommended order

1. **Finish pending tests** (two-way call, scroll, preview). Cheap, and decides whether TURN is needed.
2. **O1 + O2 + O4 + O6** as one piece of work: all in `conversations.svelte.js`, no wire change, coverable by unit tests like `history.test.js`.
3. **N3 chat visible during call** and **F3 per-conversation draft**: small, immediately noticeable, no wire change.
4. **F1 files in groups**: the biggest gap versus typical chat apps.
5. **N4 suggested replies** and **N5 meet scheduling**: reuse existing patterns (AI delegate, message cards).
6. **N1 AI ↔ DProject**: done in the DProject repo and AiChat widget, separate from DChat.
7. Need a decision first: O3, O5, wire-changing features, **N2 video conference** (participant limit, TURN), and **N6 remote desktop** (architecture decision on permissions and security).

## 6. Implemented (2026-11-20)

Pushed to `main` (`2ced5b8`, `d09c20e`). Build clean, all JS unit tests pass. No browser test recorded for these items.

### Incoming-message optimization (O1, O2, O4, O6)

All in `frontend/stores/conversations.svelte.js`, with new pure functions in `frontend/lib/thread.js` (covered by `lib/__tests__/thread.test.js`). The wire contract is unchanged.

- Each conversation has an `author:server_ts` → message index. Lookups for edit, reaction, receipt, mailbox ACK, and resync no longer scan the whole list.
- New messages are inserted directly in place. Order for equal timestamps matches the old sort.
- Copies of the active thread and `convMeta` are merged per tick. Hundreds of catch-up events become one render.
- Own-message echoes match on `server_ts` first. Text is only a fallback, and a failed message is picked only when no live message matches. Resending the same text no longer attaches to the failed bubble.

### Per-conversation draft (F3)

`frontend/stores/view.svelte.js` + `frontend/lib/drafts.js` (covered by `drafts.test.js`). Unsent typing and mentions are stored per conversation in localStorage (`dchatv2.drafts.<endpoint_id>`). Switching conversations or reloading does not erase them. In edit mode the composer content does not overwrite the draft; after the edit finishes or is cancelled, the draft returns.

### Chat stays visible during a call (N3)

The call panel has a **Minimize** button while a call is active. The panel becomes a strip above the thread (name, duration, microphone, camera, close), so chat can be read and answered. For video and screen share, the remote video shows in a floating PiP; click the PiP or the **Expand** button on the strip to return to the full view. The video elements stay mounted (only moved off-screen), so audio does not drop. If the call fails or ends, the full panel returns.

### Test steps needed

1. Two peers in a 1:1 chat. Turn one peer off, send about 50 messages plus reactions from the other, then turn it back on. Messages, order, reactions, and status must match the pre-change behavior.
2. Send "ok" twice in a row. Both show as two bubbles with their own status.
3. Type a draft in conversation A, switch to B, return to A, then reload. A's draft is still there. Edit a message then cancel: A's draft returns.
4. Video call, click Minimize. Chat is visible, audio continues, video is in PiP. Click Expand. Repeat with a voice call (no PiP) and screen share.
