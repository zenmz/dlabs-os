# DChat: new-message notifications and sound

Status 2026-11-23: phase 1 built and pushed to `main` (`14cdcf7`); a test notification showed on Windows, but the two-node scenarios are not run yet. The owner approved phase 1 with every proposal in §7 (Q1 yes, Q2 both on, Q3 phase 1 first, Q4 `localStorage` key, Q5 every message unless muted). Phase 2 not started.

## 0. What was built

- `resources/js/kernel/lib/chatNotify.js`: pure rules and the DChat contract (storage keys, prefs, directory, message parsing, quiet rules, title/body, notify mode, one-tab claim). Tests in `resources/js/kernel/lib/__tests__/chatNotify.test.js`.
- `resources/js/kernel/lib/notifySound.js`: two-note tone over Web Audio.
- `resources/js/kernel/desktop/p2pNotify.js`: listens to mailbox `msg`/`gmsg` and doc `change` `msg:` keys, dedupes per message, decides none/tone/notification, opens the conversation on click. Permission and audio unlock on the first click in the page.
- `plugins/DChat/frontend/stores/notifyDirectory.svelte.js`: writes names, titles and muted topics, and reports the conversation on screen.
- `plugins/DChat/frontend/App.svelte`: starts the directory and opens the conversation from a notification click.
- `plugins/DChat/frontend/components/SettingsDialog.svelte`: allow button and permission state, toggles for desktop notifications, sound and preview.
- Strings in `resources/js/kernel/lang/*.json` and `plugins/DChat/frontend/lang/*.json`; docs in `plugins/DChat/10-messaging.md` and `docs/00-reference/50-workspace/00-desktop-kernel.md`; test scenarios `fitur-notif-pesan-baru` and `fitur-notif-setelan`.

Differences from the plan:

- Doc `change` events are used besides the mailbox, because online group members get messages over gossip only (`carryGroup` mails only members that look offline, `stores/conversations.svelte.js:492-505`).
- Messages older than 24 hours stay quiet, so joining a conversation with old history does not notify; one notification per conversation (`tag` = topic) collapses bursts.
- The permission prompt moved from page load to the first click in the page.

Known limit: with two tabs open, the hidden tab can claim a message the user is reading in the other tab and notify it.

## 1. Request

Owner, 2026-11-23 (translated): "DChat shows no notification, so new chats are often missed. Maybe add a notification or sound ... ideally the notification shows on any laptop."

New chat messages are missed because nothing tells the user. Wanted: an OS notification plus a sound when a message arrives, working on any laptop OS (Windows, macOS, Linux). Screens touched: the OS notification itself, DChat Settings > Notifications.

## 2. Already in place

- A kernel notifier for DChat messages exists: `resources/js/kernel/desktop/p2pNotify.js`, started from `resources/js/kernel/desktop/main.js:14`. It runs while the workspace tab lives, even with the DChat window closed.
- An incoming-call notifier with the same shape: `resources/js/kernel/desktop/p2pCallNotify.js:37-66`. When clicked it opens the DChat window, and `takePendingCallOffer()` hands the offer to `App.svelte`.
- A ringtone over Web Audio: `plugins/DChat/frontend/lib/ringtone.js:13`. It already handles autoplay blocking silently.
- A per-conversation mute flag: `plugins/DChat/frontend/stores/conversations.svelte.js:789`. Today it only hides the conversation from the Unread count (`:89`, `:97`).
- Settings > Notifications only has "mute all / unmute all": `plugins/DChat/frontend/components/SettingsDialog.svelte:139-145`.
- Honest focus model for read receipts: `plugins/DChat/frontend/stores/focus.svelte.js:1-27` (DChat window on top, and the browser tab visible and focused).

## 3. Why notifications do not show today (from the code)

`p2pNotify.js:17-29` only notifies when all of these hold:

1. **The tab is hidden** (`:19`, `document.hidden`). If the browser stays visible behind another app, such as VS Code next to it, `document.hidden` is false and nothing shows. Likely the most common case.
2. **The message came through the mailbox with type `msg`** (`:18`). 1:1 messages also go through the mailbox (`plugins/DChat/frontend/service.js:59-61`, `:72`). Group messages use type `gmsg` (`service.js:78-81`), so **groups never notify**.
3. **Permission is already `granted`** (`:20`). Permission is requested once at page load without a click (`:13`). Chrome can silently block or quietly hide requests that have no user gesture, and there is no button to ask again.

Other gaps:

- The notification says "DChat" with the raw text, or the hardcoded "Pesan baru". It has no sender or group name, and no i18n.
- File and voice messages show "Pesan baru".
- Muted conversations still notify.
- Clicking only focuses the tab. It does not open DChat or the conversation.
- There is no sound at all.

Confirmed on 2026-11-23: the owner's Chrome profile blocks notifications by default, and `http://localhost:5758` was `denied` (cause 3). The owner then allowed `http://127.0.0.1:5758`, and a test notification showed. The browser treats the two addresses as separate sites, each with its own permission and its own `localStorage`.

## 4. Code path

Incoming message → p2pd SSE `mailbox` event → `resources/js/kernel/p2p/client.js:349-356` (`p2p.mailbox(app).on`) → two listeners:

- the kernel notifier `p2pNotify.js:17`, which does the notifying;
- DChat `service.js:92-103` (`onMailboxMsg`), which folds the message into the doc, but only while the DChat window is mounted.

Server side, `php artisan p2p:listen` ACKs and stores the mailbox. Group copies are folded by `plugins/DChat/Listeners/GroupMailboxFoldListener.php`. The server never notifies the user.

## 5. Scope

- **a. Copies:** two kernel notifiers, for messages (`p2pNotify.js`) and calls (`p2pCallNotify.js`). Only the message notifier changes. The DProject notifier (`p2pDProjectNotify.js`) uses toasts and is not touched.
- **b. Data:** no DB change. Settings (sound on/off, desktop notifications on/off, show preview) go in browser `localStorage`, like the existing DChat flags. The mute list has to be readable by the kernel notifier (see §7, Q4).
- **c. Other services:** none. Everything is browser-side.
- **d. Permissions/menu:** single user. The existing Settings > Notifications section is extended. No new menu.
- **e. Wording:** no existing app to copy from. Proposed strings are in step 4 below. The owner approves them.

Files:

- `resources/js/kernel/desktop/p2pNotify.js` (rewrite)
- `resources/js/kernel/lib/notifySound.js` (new; a short tone over Web Audio, same approach as `ringtone.js`)
- `resources/js/kernel/lang/en.json`, `id.json`
- `plugins/DChat/frontend/components/SettingsDialog.svelte`, `plugins/DChat/frontend/lang/en.json`, `id.json`
- `plugins/DChat/frontend/App.svelte` (open the conversation from a notification)
- `plugins/DChat/frontend/stores/conversations.svelte.js` (share the mute list; in-app sound)
- Docs: `plugins/DChat/10-messaging.md`, `plugins/DChat/docs/dchat-test-scenarios.yml`, and the kernel desktop doc under `docs/00-reference/50-workspace/`

## 6. Plan

Phase 1 runs in the browser. It works on Windows, macOS and Linux as a native OS notification, as long as one DLabsOS tab is open. The tab can be minimized, in the background, or behind another app.

1. **When to notify.** The rule becomes: notify unless the user is actually looking at DChat, meaning the tab is visible and focused and the DChat window is the focused window. This replaces "only when the tab is hidden". It covers `msg` and `gmsg`, skips the user's own messages, and skips muted conversations. Test: browser visible behind another app, then a message from a peer must show a notification.
2. **Content.** The title is the sender name, or "group name · sender". The body is the text (up to 140 characters), or "Photo", "File: name.pdf" or "Voice message". The tag is the message id, so repeat mailbox deliveries replace the notification instead of stacking. Test: text, file and voice messages, in 1:1 and in a group.
3. **Click.** Clicking focuses the tab, opens DChat and opens that conversation. It uses a pending-topic handoff, the same pattern as `takePendingCallOffer()`. Test: with DChat closed, click the notification and the right conversation is open.
4. **Settings > Notifications** gains:
   - "Desktop notifications" with an "Allow notifications" button that calls `requestPermission()` from the click. The section shows the current state. When the state is "denied", it says how to allow notifications in the browser.
   - "Message sound" (on/off).
   - "Show message content" (on/off; when off the body says "New message").
   The existing mute buttons stay. Test: each toggle changes behavior immediately.
5. **Sound.** A short tone plays on every message that notifies. While DChat is focused but on a different conversation, the sound plays but there is no OS notification. It is skipped for muted conversations. With several DLabsOS tabs open, only one tab plays it (lock in `localStorage`). Test: two tabs open, one tone per message.
6. **Docs and scenarios.** Update `10-messaging.md`, the kernel desktop doc, and add test scenarios to `dchat-test-scenarios.yml`.

Testing needs two nodes (for example Windows and Mac). Run each scenario with the DChat window closed, the tab minimized, the browser behind another app, and DChat focused on a different conversation.

Not in this plan:

- **Phase 2: notifications with no browser tab open.** The browser cannot notify once every DLabsOS tab is closed. Doing that means `p2p:listen` raises a native notification on the server: a toast through PowerShell on Windows, `osascript` on macOS, `notify-send` on Linux. That is a separate architecture decision (core or package, cross-OS tooling, knowing when no tab is open). Phase 1 should ship first.
- Web Push or a service worker: these need an external push service, against the local/P2P direction.
- Mobile notifications, the typing indicator, and badges on the OS taskbar/dock.

## 7. Open questions and assumptions

- **Q1.** Should a message in another conversation, while DChat is focused, play only a sound with no OS notification? Proposed: yes.
- **Q2.** Should sound default to on, and preview default to on? Proposed: both on.
- **Q3.** Is phase 1 (needs one DLabsOS tab open) enough for "a notification on any laptop", or is phase 2 needed too?
- **Q4.** The kernel notifier needs the mute list. Proposed: DChat writes muted topics to a small `localStorage` key that the kernel reads. This keeps the kernel blind to DChat internals. It is reversible.
- **Q5.** Should group messages notify for every message, or only for mentions? Proposed: every message, unless the group is muted.
- **Assumption, unconfirmed:** a mailbox `msg` event reaches the browser even when `p2p:listen` consumes it first. DChat's `onMailboxMsg` (`service.js:92`) already depends on this, but it has not been checked with the window closed. To confirm, send a message with DChat closed and watch the kernel listener.
- **Assumption, confirmed:** the owner's Chrome blocked the page-load permission prompt (see §3).
