# DChat: delete a message for everyone (F2)

Status 2026-11-23: built, not yet tested between nodes. Owner decisions 2026-11-23: every member can delete their own messages (1:1, groups with or without admins); group admins can also delete any message in their group; no time limit (Q1); the edit race is recorded as finding `edit-dibatalkan-lipatan-mailbox` in `20261119-dchat-initial-findings.yml` and fixed separately (Q2).

Built as planned: `lib/deletion.js` (+ test), `service.js` (`deleteMessage`, `del:` in `crdtHistory`, + history test), `stores/conversations.svelte.js` (`applyDeletion`, `pendingDeletions`, `canDelete`, `deleteForEveryone`; reactions ignored on deleted messages), `stores/view.svelte.js` (confirm, reply/edit/forward refuse deleted), `components/MessageBubble.svelte` + `dchat.css` (deleted line, delete action), `resources/js/kernel/lib/chatNotify.js` (+ test), strings, `README.md` wire contract, `10-messaging.md`, scenario `fitur-hapus-untuk-semua`.

## 1. Request

F2 in `20261120-dchat-optimization-and-features.md` §3: "Delete message for everyone. `onChange` deliberately ignores `msg:` deletions. Yes: a `deleted` marker in the message value; old peers keep showing the old text." On 2026-11-23 the owner asked for items that wait on nobody; F2 is next after forwarding.

The sender deletes one of their own messages, or a group admin deletes any message in the group, and every member sees a deleted line in its place. Screens touched: the message hover actions, the bubble, the sidebar preview and the reply quote.

## 2. Already in place

- Messages live in the conversation doc under `msg:{author}:{ts}`; an edit overwrites the same key (`service.js:105-110`, `stores/conversations.svelte.js:542`).
- `onChange` ignores a deleted `msg:` key (`stores/conversations.svelte.js:325-340`), and `applyMsg` updates an existing message in place (`:346-401`), keeping the old `file` when the new value has none.
- The doc is a CRDT (Automerge) with `put`/`delete` (`docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md`).
- 1:1 messages also travel by mailbox; the receiver's browser folds them into the doc with a `put` of the original value (`service.js:92-103`). Group copies are folded on the server the same way (`Listeners/GroupMailboxFoldListener.php:44`).
- The kernel notifier skips edits but would notify a value it does not understand (`resources/js/kernel/lib/chatNotify.js`).

## 3. The trap: a marker inside `msg:` can be undone

F2 in the analysis proposed a `deleted` marker inside the message value. That marker can be lost:

1. A sends a 1:1 message to B while B is offline. The message is in the doc and in B's mailbox.
2. A deletes it: `msg:A:ts` becomes `{deleted: true}`.
3. B comes online. The mailbox item arrives first and B's browser folds it with a `put` of the **original** text on the same key, before B has synced A's delete.
4. The two writes are concurrent for the CRDT. The winner is decided by actor order, not by time, so the original text can win and spread back to everyone.

Edits have the same exposure today; it is out of scope here but noted in §7.

So the deletion uses its **own key**: `del:{author}:{ts}` with value `{by: <deleter id>}`. No mailbox fold ever writes that key, so nothing can undo it. When the deleter is the author, the `msg:` value is also overwritten with `{deleted: true}` to drop the text from the current state; an admin leaves the author's key alone. The `del:` key is what the screen trusts.

## 4. Scope

- **a. Copies:** one message pipeline (`onChange` → `applyMsg`), plus the kernel notifier rules. The server fold (`GroupMailboxFoldListener`) is not touched: the `del:` key makes its re-fold harmless.
- **b. Data:** no DB change. New doc key prefix `del:` (wire addition). Old peers ignore unknown prefixes, so they keep showing the original message until they update.
- **c. Other services:** none.
- **d. Permissions/menu:** a new hover action on own messages, and on every message of a group where the user is an admin (`group.admins`, folded from system messages in `stores/groups.svelte.js:199`). Groups without admins (old open-mode groups) allow own messages only, although `canManage` (`lib/groups.js:188`) lets every member manage them.
- **e. Wording:** proposed below; the owner approves it.

Files:

- `service.js` (`deleteMessage(topic, author, ts)`: `put del:{author}:{ts}` = `{by: self}`; when `author` is self, also overwrite `msg:{self}:{ts}` with `{deleted: true, origin}`)
- `stores/conversations.svelte.js` (route `del:` in `onChange`; `deleted` flag on the message; keep it through `applyMsg` re-folds; preview, quote and search use the deleted text; history load reads `del:` keys)
- `stores/view.svelte.js` (`deleteForEveryone(m)` behind `ctx.ui.confirm`; `canForward` and edit refuse deleted messages)
- `components/MessageBubble.svelte` (delete action; deleted bubble: italic "This message was deleted", no file, no reactions, no actions)
- `resources/js/kernel/lib/chatNotify.js` (+ test): a `{deleted: true}` value is quiet
- `lang/*.json`; docs `10-messaging.md`, `README.md` wire contract, `dchat-test-scenarios.yml`

## 5. Plan

1. **Write.** "Hapus untuk semua" on own messages, and for a group admin on any message (text, file, voice, card, invite; not system lines, not already deleted, not still sending). A confirm dialog first. Then the `del:` key, then (own message only) the `msg:` overwrite. Test: the bubble turns into the deleted line on every member; an admin deleting a member's message works the same.
2. **Read.** `onChange` routes `del:{author}:{ts}` to mark the message deleted, **only when `by` is the author, or `by` is an admin of that group by the receiver's own folded admin list**. A 1:1 conversation only accepts `by` = author. If the `del:` key arrives before the message, it is remembered and applied when the message lands. Test: delete while the peer is offline, then bring it online; the message never shows. A non-admin forging `by` for someone else's message is ignored.
3. **Show.** Deleted bubble: "Pesan ini dihapus" (by the author) or "Pesan ini dihapus oleh {admin}" (by an admin), no text, no file, no reactions, no actions. Sidebar preview and reply quotes show the same line. Chat search skips it. Test: reply to a message, then delete the original; the quote shows the deleted line.
4. **Notifier.** A `{deleted: true}` value never notifies. Test: unit test in `chatNotify.test.js`.
5. **Docs and scenarios.** Wire contract gains `del:`; `10-messaging.md` §Deleting; scenario `fitur-hapus-untuk-semua`.

Proposed strings (id / en): "Hapus untuk semua" / "Delete for everyone"; confirm "Hapus pesan ini untuk semua orang? Penerima yang sudah membacanya tidak bisa dibatalkan." / "Delete this message for everyone? People who already read it cannot unread it."; "Pesan ini dihapus" / "This message was deleted"; "Pesan ini dihapus oleh {name}" / "This message was deleted by {name}".

Not in this plan: "delete for me" (local hide), a time limit, recalling a notification already shown, and fixing the same race for edits.

## 6. Limits to state plainly

- The text stays in the CRDT history on every device and in any notification already shown; deletion hides it on screen, it does not erase it. Downloaded file bytes stay on the receivers' disks.
- Old DChat versions keep showing the message until they update.
- The doc does not sign writes, so `by` is a claim, not a proof. Step 2 checks the claim against the receiver's own admin list, which stops normal clients; a member who forges `by` as an admin's id is outside the single-user trust model.
- Admin status is checked against the receiver's current admin list, not the list at the time of deletion. A deletion by an admin who was later demoted still applies if it arrived first, and is ignored if it arrives after the demotion.

## 7. Open questions

- **Q1.** No time limit? Proposed: none.
- **Q2.** The same mailbox-fold race can undo an **edit** (the original text comes back). Record it as a finding and fix it separately? Proposed: record it in `20261119-dchat-initial-findings.yml`, do not fix in F2.
