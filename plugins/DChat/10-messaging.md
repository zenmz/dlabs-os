# DChat messaging

Conversation behavior: replies, reactions, receipts, delivery, history, deletion, encryption, mentions, media, invites. Read before touching `stores/conversations.svelte.js` or the wire ([contract](README.md#wire-contract-must-be-preserved)).

## Replies and edits

Stored in the message value: `Msg{author,text,ts,reply_to_author?,reply_to_ts?}`. An edit writes `edit:{author}:{ts}` = `{text, at}` and, for older peers, also overwrites `text` in `msg:` (`ts` is not the edit time). Readers let `edit:` win (`lib/edit.js`), because a mailbox fold may re-put the original `msg:`. Catch-up sync emits `"edit"`, not a duplicate `"message"`, including edits made while a peer was offline.

## Reactions

One per person per message (key `{msg_author}:{msg_ts}:{reactor}` → emoji). Re-reacting overwrites; removal is a tombstone merged normally.

## Receipts

- **`delivered`**: automatic when another's message becomes known (gossip or catch-up). Proof the message is on the recipient's device.
- **`read`**: fired by `markRead` when the user actually sees the conversation. Best-effort, no retry. One receipt per (topic, author) with the latest `ts`, applied cumulatively.
- **Groups**: `read` events carry `by`. Status turns blue only when ALL other members read; otherwise `delivered` + "Read N/M".
- **Unread after reload**: unread counts live in memory, so `restoreUnread()` rebuilds them each time a history loads: messages from others newer than my own `read` receipt for that author (`readByMe` from `crdtHistory`), excluding system lines and deleted messages.
- **Focus gate**: `windowActive = kernelFocused && browserFocused` (`windowFocused()` space-aware; tab visible and `document.hasFocus()`). While blurred, messages stay unread until `flushRead()` (idempotent). Default `kernelFocused=false`.
- 1:1 status rises from a real transport ACK: mailbox `delivered` event (topic `mailbox:dchat:{author}:{ts}`). Groups have no ACK and use a connectivity heuristic.

## Dual-carry (1:1)

| Path | Role |
|---|---|
| doc/CRDT ([`doc()`](../../docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md)) | history + peer sync, key `msg:{author}:{ts}` |
| mailbox ([`mailbox()`](../../docs/00-reference/50-workspace/70-p2p/40-mailbox.md)) | store-and-forward (`app=dchat`, id `{author}:{ts}`), held until TTL |

Groups also use the mailbox with type `gmsg` ([`50-groups.md`](50-groups.md#group-mailbox)). For 1:1 the recipient folds the mailbox payload into the doc under the same key, so it is idempotent. Folding happens in the frontend (`service.js`) and server-side in `Listeners/MailboxMessageFoldListener` (registered in `DChatServiceProvider`) via `p2p:listen`, so messages are stored with no tab open.

## History window

All history stays in memory; only the DOM is bounded: `lib/window.js` renders the last `WINDOW_STEP` (60), scrolling up adds a step (`view.loadOlder`). Rendering 2,006 bubbles gave `scrollHeight` 139,742 px and a scroll loop that did not finish in 45 s. `crdtHistory()` still folds all entries once per topic; kernel pagination is not used because `entries()` sorts by key (author first), so "last N by key" is not "newest N".

## Deleting a contact/group

`removeContact`/`removeGroupLocal` call `svc.forgetDoc(topic)` (`POST /docs/forget`); otherwise the doc rebuilds the conversation on reload with a raw hex id. `conversations.afterRemove` also clears the `joined` set, or `ensureJoined` returns early and the next message is silent.

Deletion is **local**: peers keep copies, and new messages from them (or re-joining the topic) rebuild the conversation. Survives reload and daemon restart. The dialog must NOT say "cannot be undone".

## Deleting a message for everyone

Every member can delete their own messages; a group admin (`group.admins`) can delete any message in that group. Groups without admins and 1:1 conversations allow own messages only.

- `svc.deleteMessage(topic, author, ts)` writes `del:{author}:{ts}` = `{by}`; when the deleter is the author it also overwrites `msg:` with `{deleted: true, origin}`.
- The deletion lives in its own key because a mailbox fold re-puts `msg:` with the original value (`service.js` `onMailboxMsg`, `GroupMailboxFoldListener`) and can win the CRDT merge; nothing ever re-writes `del:`.
- Receivers honor `del:` only when `by` is the author or is in their own folded admin list for that group (`lib/deletion.js`). A `del:` that lands before its message waits in `pendingDeletions`.
- The bubble shows "Pesan ini dihapus" or "Pesan ini dihapus oleh {name}"; text, file, reactions, reply quote and actions go away. Sidebar preview and quotes show the same line; the message notifier stays quiet for `{deleted: true}`.
- Limits: the text stays in the CRDT history and in notifications already shown; downloaded bytes stay on disk; old DChat versions keep showing the message; `by` is an unsigned claim.

## Encryption

- **1:1**: `setDocKey(topic, {peer})` on open (frontend) and `setDocKey($topic, $author)` before `docPut` (server listener). Values are ECDH-encrypted ([`30-doc-fabric.md`](../../docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md)).
- **Groups**: random 32-byte `keyHex` (`lib/groups.js::genGroupKey`), registered via `setDocKey(topic,{keyHex})`, carried in the invite (safe: the invite is an ECDH-encrypted 1:1 message). Old groups without `keyHex` stay plaintext.
- **Rotation**: kernel keeps a list of keys per topic (newest encrypts, all tried on decrypt: `state.rs::topic_keys`, `doc.rs::dec_value`); frontend keeps epoch-tagged history (`lib/groups.js::groupKeys`).
  - `groups.removeMember()` drops the member, bumps epoch, sends the new key 1:1 (`dchat:groupkey:`, `lib/groupkeys.js`) to remaining members only.
  - Receivers accept a key only if the sender is a recorded member AND the epoch is higher; otherwise any contact knowing the topic could hijack the group.
  - Later messages are unreadable to the removed member; messages already on their device cannot be recalled.
  - Invites carry the whole key history (`keys`), so new members read history. Closing history later needs only-latest-key plus a "before you joined" UI marker. Invites with only `keyHex` count as epoch 0.
- **Key cap 64, MUST match in two places**: `lib/groups.js::MAX_KEYS` and `daemons/p2p/src/state.rs::MAX_TOPIC_KEYS`. The kernel truncates excess keys, so a larger frontend history silently loses keys; a 16-vs-8 mismatch once made groups lose their oldest messages for all members. A JS test reads the Rust constant.

## Mentions, voice, media

- **Mention**: `@[<endpoint_id>]` inside plain text (daemon treats it as opaque); client renders `@Name` from local contacts; "mentioned" = text contains `@[myId]`.
- **Voice note**: via `sendFile` (direct-only), file name `dchat-voice-<ms>.webm` (marker + duration, since webm/opus lacks duration). Receiver detects the prefix → `VoiceNote.svelte` (decoded waveform, flat-bar fallback). Sender keeps a `localUrl` blob to replay.
- **Image/video**: via blobs, detected by extension/mime (voice `.webm` excluded); thumbnail → lightbox `MediaViewer.svelte`.

## Search

The sidebar box filters conversations by name and, from 2 characters, lists matching messages of every conversation under "Messages" (`searchMessages`, newest 50). History is already in memory, so nothing is fetched. A result opens its conversation with the thread search filled. Both searches share `lib/search.js`: text (mentions by name) and file names; not system, deleted, locked, invite or card messages, nor voice file names.

## Forwarding

The Forward hover action (`view.canForward`) is shown on text, file, photo, video and voice messages; not on group invites (the text carries the group key), cards (own share flow), locked, system or failed messages. The dialog lists every other conversation. Forwarding opens the target first, because `deliver()` and `sendBlobMessage()` use the open conversation, then sends a new message: text as is (mentions stay encoded, no reply quote), files re-uploaded from the local daemon bytes with the same name and `voice`/`media` meta. A file whose bytes are not on this device yet is refused with a toast before the view changes. No "Forwarded" label and no wire change.

## Notifications

`frontend/notify/messages.js`, started by `frontend/boot.js` (manifest `"boot": true`), sends each notifying message through `ctx.notify` (kind `message`, `dedupe_key` `topic:author:ts`, `group_key` topic), so it works with the DChat window closed while one DLabsOS tab is open; the kernel host decides banner, desktop notification and sound ([`45-notifications.md`](../../docs/00-reference/50-workspace/45-notifications.md)). DChat feeds it through `stores/notifyDirectory.svelte.js`: contact names, conversation titles, muted topics (localStorage `dlabsos.dchat.notify.directory`) and the conversation on screen (`reportViewingConversation`). Settings > Notifications writes `dlabsos.dchat.notify.prefs` (desktop, sound, preview; all on by default) and asks for permission from a click.

- Notifies 1:1 and group messages from others; skips muted conversations, system lines, edits and messages older than 24 hours (history replay on join).
- While the user reads that conversation: nothing. DChat in front on another conversation: tone only. Anywhere else: OS notification + tone.
- One notification per conversation (`tag` = topic); several tabs play one tone (`dlabsos.dchat.notify.lock`).
- Clicking opens DChat with `args.topic` (`openIntent`); `App.svelte` opens that conversation at mount or through `ctx.window.onArgs`. Opening a conversation resolves its notifications (`resolve({ group_key: topic })`).
- Permission, directory and prefs are per origin: `http://localhost:5758` and `http://127.0.0.1:5758` are separate sites, so each needs notifications allowed and DChat opened once.

## Group invites

A group is a frontend construct (localStorage cache plus node copy, see [`50-groups.md`](50-groups.md); random topic). The invite goes as a 1:1 message `dchat:invite:<base64(JSON{topic,title,members,keyHex})>` to each participant; the receiver's Join card saves the group with the **inviter's topic** and joins. Being a normal 1:1 message it is durable. The creator auto-joins. Requires inviter and receiver to be contacts and DChat opened once on the receiver (`joinAllKnown()`).
