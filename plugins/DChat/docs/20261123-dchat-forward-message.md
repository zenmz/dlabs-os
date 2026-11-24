# DChat: forward a message or file (F4)

Status 2026-11-23: built, not yet tested between two nodes. The owner approved every proposal in §6 (Q1 invites hidden, Q2 cards not yet, Q3 no label, Q4 the view moves to the target).

Built as planned:

- `stores/conversations.svelte.js`: `fileForForward(m)` and `sendForwardedFile(file, original)`.
- `stores/view.svelte.js`: `canForward(m)`, `openForwardDialog(m)`, `forwardTo(target, m)`.
- `components/ForwardDialog.svelte` (new), Forward action in `components/MessageBubble.svelte`.
- `forward` icon registered in `resources/js/kernel/components/icons.js`.
- Strings in `lang/*.json`; `10-messaging.md` §Forwarding; scenario `fitur-teruskan-pesan`.

Besides invites and cards, locked, system and failed messages are not forwardable either.

## 1. Request

F4 in `20261120-dchat-optimization-and-features.md` §3: "Forward message/file. None. No wire change, resend as a new message." On 2026-11-23 the owner asked to work on items that wait on nobody; F4 was the recommended first one.

The user picks a message, chooses another conversation, and the message goes there as a new message. Screens touched: the message hover actions and a new "forward to" dialog.

## 2. Already in place

- Hover actions on each bubble: react, reply, edit (`components/MessageBubble.svelte:199-212`).
- Sending text: `view.sendMsg()` → `conversations.deliver(topic, text, …)` (`stores/view.svelte.js:187-204`, `stores/conversations.svelte.js:509`).
- Sending a file: `sendBlobMessage(file, meta, kind)` uploads bytes to each recipient, then records the message (`stores/conversations.svelte.js:591-624`).
- Reading received bytes: `svc.fileUrl(id)` (`resources/js/kernel/p2p/client.js:372`), status per blob from `lib/blobs.js:16` (`mediaSrc`, `blobStatus`).
- Dialog pattern: `ctx.ui.dialog({ component, chrome: false, … })` (`stores/view.svelte.js:410-428`).
- A conversation picker exists in `components/ShareView.svelte` (direct conversations only, for cards).

## 3. Code path and constraint

`deliver()` and `sendBlobMessage()` both read the **selected** conversation (`selected`, `currentTopic`) for the peer and recipients. Sending into a conversation that is not open would use the wrong peer.

So the forward flow opens the target conversation first (`view.selectConversation(target)`), then sends through the normal paths. No change to `deliver()` or `sendBlobMessage()`, and the user lands where the message went.

## 4. Scope

- **a. Copies:** one send path for text and one for files. The share window (`ShareView.svelte`) is a separate flow for cards and is not touched.
- **b. Data:** no DB change, no wire change. A forwarded text is a normal `msg:` value; a forwarded file is a new upload with a new message record.
- **c. Other services:** none.
- **d. Permissions/menu:** single user. A new hover action on the bubble; no new menu.
- **e. Wording:** new strings, proposed below; the owner approves them.

Files:

- `components/MessageBubble.svelte` (forward action)
- `components/ForwardDialog.svelte` (new: conversation list with search, like the sidebar rows)
- `stores/view.svelte.js` (`openForwardDialog(m)`, `forwardTo(conv, m)`)
- `stores/conversations.svelte.js` (`fetchFileForForward(m)`: bytes from the local daemon as a `File`)
- `lang/en.json`, `lang/id.json`
- Docs: `10-messaging.md`, `dchat-test-scenarios.yml`

## 5. Plan

1. **Action.** A "Forward" icon in the bubble hover actions for text, file, photo, video and voice messages. Hidden for group invites and cards (see §6). Test: the icon shows on those kinds only.
2. **Dialog.** "Teruskan ke…" with a search box and every conversation (1:1 and group) except the current one. Clicking one forwards and closes the dialog. Test: search filters; the current conversation is not listed.
3. **Text.** Open the target, then `deliver(target.topic, m.text)`. Mentions stay encoded and render from local contacts. The reply quote is not carried. Test: forwarded text arrives once on the other peer, in the right conversation.
4. **File, photo, video, voice.** Fetch the bytes from `svc.fileUrl(m.file.id)` (or `m.file.localUrl` for own messages), build a `File` with the original name and type, open the target, then send through `sendBlobMessage` with the same `meta` (keeps `voice`/`durationMs`/`media`). If the bytes are not on this device yet (status not ready), the action shows a toast "File belum terunduh, tunggu sampai selesai" and does nothing. Test: forward a received PDF, photo and voice note to a group; members can open them.
5. **Docs and scenarios.** Add a "Forward" line to `10-messaging.md` and a scenario `fitur-teruskan-pesan`.

Proposed strings (id / en): "Teruskan" / "Forward", "Teruskan ke…" / "Forward to…", "Cari percakapan…" / "Search conversations…", "File belum terunduh, tunggu sampai selesai" / "File not downloaded yet, wait until it finishes".

Not in this plan: forwarding to several conversations at once; a "Forwarded" label on the bubble (needs a new field in the message value that old peers ignore; can follow later); forwarding invites and cards.

## 6. Open questions

- **Q1.** Group invites are not forwardable, because the invite text carries the group key and would hand it to a non-member. Proposed: hide the action on invites.
- **Q2.** Cards come from other packages through the share flow, which records what was shared (`lib/share.js`). Proposed: no forwarding for cards in this step.
- **Q3.** Should the bubble show a "Diteruskan" label? Proposed: not in this step (it changes the message value).
- **Q4.** After forwarding, the view moves to the target conversation. Proposed: yes, because the send paths need it open and the user sees the result.
