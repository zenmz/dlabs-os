# DChat groups

Group membership, admins, system messages, leave/rename/photo, group mailbox, node-side storage. Read before touching `stores/groups.svelte.js`, `lib/groupsys.js`, `lib/groupsync.js`, `Listeners/GroupMailboxFoldListener.php`, or `GroupController`. Keys, rotation and invites: [`10-messaging.md`](10-messaging.md).

## System messages

A `msg:` value carries `sys: {type, members}` next to a human-readable `text`. Peers without the feature show it as a plain message.

| `type` | Payload | Who may write |
|---|---|---|
| `create` | `members`, `admins` | Creator, once (oldest wins) |
| `add`, `remove`, `promote`, `demote` | `members` | Admin |
| `leave` | none | Self |
| `rename` | `title` | Any member |
| `avatar` | `image` | Any member |

`@all` in a group is plain text, not a token.

## Admins

- New groups write `sys.create` first; the creator is the first admin. Invites carry `admins`; an invite from an old peer without the field means a group without admins.
- Members and admins are **recomputed**, not stored as truth: `foldMembership` (`lib/groupsys.js`) replays all system messages by time and skips any whose author was not admin at that point. The CRDT doc converges, so every node gets the same result; localStorage and node copies are caches.
- Only admins add/remove/promote/demote. Key rotation (`dchat:groupkey:`) is accepted only from an admin; an invite for a known group is used only if from an admin.
- No admin left: the longest-standing member becomes admin.
- **Legacy groups** (no `sys.create`) stay open: any member manages members, system messages apply one by one, types other than `add`/`remove` do not change members.
- Limit: an old-version peer ignores admins; if it changes members in a new group, new peers skip it and member lists diverge.

## Add, remove, leave, rename, photo

- **Add**: new member gets a normal 1:1 invite, then `sys.add` is written.
- **Remove**: `sys.remove` is written first (old key, so the removed member can read it), then the key rotates. The removed node marks the group `inactive`: history readable, composer replaced by a notice.
- **Replace key**: a manager can rotate the key without removing anyone (member list > Replace group key). Only later messages are protected; older messages keep the old key.
- **Leave** (`sys.leave`): written with the current key, then the node is `inactive`. Afterwards **only the longest-standing admin** rotates the key, so two admins never create different keys in one epoch. Trigger: a `leave` newer than the group's `keyRotatedAt`. If that admin is offline, rotation waits and the leaver can still read new messages. Legacy groups do not auto-rotate. "Delete group" sends `sys.leave` first if still a member.
- **Photo**: cropped to 256x256 JPEG in the browser (`lib/avatar.js`, max 64 KB), stored inside the system message, not as a blob, so it reaches members who are not contacts of the sender.
- **Files/photos/voice**: bytes go to each member over the 1:1 blob path (`sendFile`, max 3 in parallel), so offline recipients and custody work as in 1:1. File metadata is written once in the group doc. Blob id = sha256 of content, identical for all recipients. Bytes to a member who is not the sender's contact may be refused by the daemon.

## Message status

WhatsApp model: double grey tick only when **all** other members received; blue only when all read. A reader counts as received. `read` receipts are cumulative to older messages. "N/M read" on own messages opens **Message info**: Read by, Delivered to, Not received. Receipts from members who left are ignored. 1:1 is the group case with one other member.

## Group mailbox

Group messages are written to the group doc and also carried through the mailbox (`app=dchat`, type **`gmsg`**, id `{author}:{ts}`) so they arrive even if sender and recipient are never online together.

- **Sender** (`carryGroup`, `stores/conversations.svelte.js`): copy only to members not seen connected on the topic; after 30 s, also to members with no `delivered`/`read` receipt. System messages go once, no recheck; `sys.remove` also goes to the removed member.
- **Recipient** folds **server-side** in `Listeners/GroupMailboxFoldListener.php`: only server frames carry the kernel's `sender`, so only there can it check sender = message author and sender is a group member (per `dchat_groups`). The browser sees the result through the normal doc `change` event.
- Before writing, the listener registers the **whole** key history, oldest to newest (`P2pService::setDocKeyHex`): the kernel encrypts with the last registered key and re-registering an old key moves it to the front. If registration fails, nothing is written, so no plaintext lands in the group doc.
- The type is deliberately not `msg`: `Listeners/MailboxMessageFoldListener` folds `msg` as 1:1 and calls `setDocKey(topic, peer)`, which would put the 1:1 ECDH key ahead of the group key.
- Limits: groups unknown to the server (invite not yet received) are ignored; messages still arrive by doc sync. If the server's key copy lags the browser (rotation not yet sent to `/groups`), folded messages use an old key still held by all members, including removed ones.

## Node-side storage (`dchat_groups`)

Group keys are random, shared only through invites, so they cannot be recomputed like 1:1 keys; localStorage alone loses history when browser data is cleared.

- Table `dchat_groups` (model `ChatGroup`), one row per `(owner_endpoint_id, topic)`. `keys` is cast `encrypted:array` (not plain in SQLite). Owner = daemon identity (`P2pService::endpointId()`); daemon down = `503`. Migrations add `admins`, `avatar`, `key_rotated_ms`.
- Endpoints (`GroupController`): `GET /api/plugins/dchat/groups`, `PUT /groups/{topic}`, `DELETE /groups/{topic}`. `PUT` always **merges** key history (cap 64 = `MAX_TOPIC_KEYS`); name and members are overwritten only if the incoming `updatedAt` is not older.
- localStorage stays the cache and is read first. `saveGroups` stamps `updatedAt`; the store queues changes in `dchatv2.groupsync.*` and pushes them to the node; failed pushes retry on the next change or boot.
- Boot merge (`lib/groupsync.js`): keys always merged, rest follows the most recently changed copy. Node-only groups reappear and are joined; browser-only groups are uploaded (also the migration path for old groups).
- Limits: groups are per node (moving to another node needs a new invite). A group deleted in one browser can reappear if another browser on the same node still holds it. Changing `APP_KEY` makes the `keys` column unreadable.
