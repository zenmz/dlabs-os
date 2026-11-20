# DChat group design, phase 3-4

Design and implementation record for: node-side storage (1), group admin (2), mailbox (3), leave/rename/photo (4). Risks and features come from [`20261120-dchat-group-chat-analysis.md`](20261120-dchat-group-chat-analysis.md) (R1-R3, G-F3, G-F5, G-F6). Final behavior: [`../50-groups.md`](../50-groups.md). Items 1-4 are implemented and pushed to `main` in `0b1457f` (section 8), not browser-tested (waits for all nodes on the new version). Group call (G-F8) is out: waits for the TURN decision. Design still awaits owner review.

Sources: `lib/groups.js`, `stores/groups.svelte.js`, `stores/conversations.svelte.js`, `service.js`, `Listeners/PackageTransferListener.php`, `DChatServiceProvider.php`, core `MailboxMessageFoldListener.php`, `P2pService.php`, kernel `daemons/p2p/src/doc.rs`, `state.rs`.

## 0. Facts shaping the design

- **The kernel does not persist topic keys**: `topic_keys` is memory-only; docs on disk are encrypted. If nobody registers keys after a daemon restart, the group doc is unreadable and cannot be written correctly.
- **The last registered key becomes the encryption key**: `remember_topic_key` puts a new key first. If core's mailbox fold listener called `setDocKey(topic, peer)` for a group topic, the 1:1 ECDH key would move ahead and later writes would use the wrong key. So group mailbox messages must **not** use `msg_type: 'msg'`.
- Core's listener folds only `msg_type: 'msg'`; a new group type can be handled by DChat's own listener.
- DChat already has a server-side listener pattern: `PackageTransferListener` listens to `P2pInboundEvent`, registered in `DChatServiceProvider`. The group listener follows it without touching core.
- The package README said the backend carries no conversation semantics; items 1 and 3 change that and the README is updated in the same commit.

## 1. Groups and keys stored on the node (R1)

Problem: list, members and key history exist only in localStorage; clearing browser data loses the group and makes history unreadable.

**Table `dchat_groups`** (package migration):

| Column | Content |
|---|---|
| `topic` | Primary key, 64 hex |
| `owner_endpoint_id` | Owning node identity (same namespace as localStorage) |
| `title` | Group name |
| `members` | JSON, member `endpoint_id`s except self |
| `admins` | JSON admin list (item 2); empty for old groups |
| `keys` | JSON `[{hex, epoch}]`, max 64, cast `encrypted:array` |
| `avatar` | Nullable (item 4) |
| `left_at` | Nullable, set when we left |
| `created_at`, `updated_at` | Standard |

Keys are encrypted with `APP_KEY`: equivalent to localStorage security (one machine, one user) but unreadable if only the SQLite file is copied. `app/KeyVault/` is not used: it is for passphrase-unlocked hot keys, while group keys must be usable by the daemon without interaction.

**Endpoints** (`routes.php`, prefix `api/plugins/dchat`, same `browser.origin` middleware): `GET /groups` (all groups of the active identity), `PUT /groups/{topic}` (upsert whole state), `DELETE /groups/{topic}`.

**Frontend**:
- `lib/groups.js` keeps the rules (epoch, cap 64, legacy normalization); `saveGroups` also pushes changed groups to `PUT /groups/{topic}`.
- `groups.boot()` reads `GET /groups` and merges with localStorage: keys via `mergeGroupKey` (highest epoch wins), members and name by latest `updated_at`.
- One-time migration: server empty but localStorage not, upload all local groups. Nothing is deleted from localStorage; it stays the cache.
- A failed `PUT` stays in localStorage and is resent at the next `boot()`.

**Key registration from the server.** The DChat backend registers all group keys with the daemon (`POST /docs/key` with `key_hex`) before the group listener (item 3) writes, and after a daemon restart is detected, so group docs are writable with no tab open. Keys go oldest epoch to newest, as in the frontend, so the newest stays first. `P2pService` only had `setDocKey(topic, peer)`; a `key_hex` variant is needed. It stays domain-blind: PHP only forwards hex to an endpoint the daemon already accepts.

Limits: if `APP_KEY` changes, keys in the table are unreadable (localStorage remains a backup while the same browser is intact). Groups are per node: another browser on the **same node** is covered; another **node** needs a new invite.

## 2. Group admin (R3, G-F6)

Problem: any member can remove others and rotate keys; receivers accept rotation from anyone; two members can remove each other and lists diverge.

**Roles.** Group has `admins`; the creator is the first; several allowed.
- Admin only: add members, remove members (with key rotation), promote/demote admins.
- Any member: send, rename, change photo (WhatsApp default), leave.

**Membership derived from the system-message log**, not stored separately (the key change). Before, each node kept its own list and system messages patched it. Now:
- A new group writes `sys: {type: 'create', members, admins}`.
- Members and admins are recomputed by replaying all system messages in the doc ordered by time; each is checked: was the author admin **at that time**? If not, it is skipped.
- The CRDT converges, so all nodes with the same doc get the same result; table and localStorage lists are caches.
- The pure function `foldMembership(sysMessages)` in `lib/groupsys.js` (testable without a browser) replaces `applySys`.

| `type` | Payload | Valid writer |
|---|---|---|
| `create` | `members`, `admins` | Creator, once (oldest wins) |
| `add`, `remove`, `promote`, `demote` | `members` | Admin |
| `leave` | none | Self (item 4) |
| `rename` | `title` | Any member |
| `avatar` | none | Any member |

Key rotation (`dchat:groupkey:`) is accepted only from admins; current epoch rules stay. When the last admin leaves or is removed, the longest-standing member (earliest in the log) becomes admin, computed by `foldMembership`, so no extra message and identical on all nodes. Invites carry `admins` so a new member knows them before pulling the doc log.

**Old groups and old peers**
- Existing groups have no `create`, hence no admins, and stay in **open mode**: any member adds/removes, as before. There is no safe way to determine the creator; claiming admin unilaterally reopens R3.
- An **old-version peer in a new group** knows no admins; if it removes a member, new peers reject the change and the old peer's list diverges. So the admin feature is effective once all members run the new version. System messages keep readable text, so old peers still see what happened.

UI: member panel marks "Admin"; "Add member", "Remove", "Make admin" only for admins; open-mode groups look unchanged.

## 3. Group messages via mailbox (R2)

Problem: group messages spread only through doc sync between online members; if the sender goes offline before the recipient comes online and no third member bridges, they stall.

**New mailbox type `gmsg`** in app `dchat`, separate from `msg` (reason in section 0). Payload `{topic, author, ts, text | file | sys, replyTo}`, same shape as `msg`; correlation id `{author}:{ts}`, so kernel dedupe per `(app, id)` holds.

**Sender** (`service.send`, `sendFileMessage`, `sendSystem`) deposits a copy only for members **not connected** (by `pinnedLinks`); online members get it by doc sync. To cover a member that looks connected and drops before sync finishes, a copy also goes to members with no `delivered` receipt after 30 s (the 30 s is a proposal, tune after testing).

**Recipient, server side**: `Listeners/GroupMailboxFoldListener.php`:
1. Find the group in `dchat_groups`; unknown topic or non-member sender: ignore the frame.
2. Register the group keys with the daemon (item 1).
3. Write to the doc under `msg:{author}:{ts}` (idempotent, as in 1:1).
4. For file messages, pull bytes from the sender (same pattern as `pullFileBytes` in the core listener).

**Recipient, browser**: `onMailboxMsg` in `service.js` was planned to fold `gmsg` too so messages show immediately with a tab open (see section 8: dropped).

Status is unchanged: the WhatsApp model keeps using doc receipts; the mailbox only adds a delivery path. Item 3 needs item 1: without server-side keys the listener cannot write when no tab is open.

## 4. Leave (G-F3), rename and photo (G-F5)

**Leave**
- "Leave group" button in the member panel. Writes `sys: {type: 'leave'}`, sets `left_at`, and the composer is disabled with "You left this group". History stays readable, as in WhatsApp.
- "Delete group" remains and deletes the group and its history from this device.
- Key rotation after a leave is done by an admin; the first admin node that sees `leave` rotates (revised in section 8). If no admin is online, rotation waits and the leaver can technically still read new messages; the README must say so.
- Last admin leaves: admin rights move automatically (item 2).

**Rename**: any member, via the group header; written as `sys: {type: 'rename', title}` with readable text (e.g. "Ani renamed the group to Tim Rilis"); latest name computed by `foldMembership`.

**Photo**: resized in the browser to 256x256 JPEG, target under 32 KB (loosened to 64 KB, section 8). Planned as doc key `meta:avatar` (LWW) rather than a blob, because the blob path only sends to known contacts while the photo must reach all members; announced via `sys: {type: 'avatar'}`. Cost: the CRDT never shrinks, so each change adds up to the photo size to doc history.

## 5. Work order

| Order | Work | Size | Touches |
|---|---|---|---|
| 1 | Node storage | Medium | migration, model, controller, route, `P2pService` (`key_hex` variant), `lib/groups.js`, `stores/groups.svelte.js` |
| 2 | Admin and `foldMembership` | Medium-large | `lib/groupsys.js`, `stores/groups.svelte.js`, `conversations.svelte.js`, `ThreadHeader.svelte` |
| 3 | Leave, rename, photo | Medium | `stores/groups.svelte.js`, `ThreadHeader.svelte`, `Composer.svelte`, avatar |
| 4 | Group mailbox | Medium | `service.js`, new package listener, `DChatServiceProvider.php` |

Mailbox goes last: the listener is safer once the member rules (item 2) exist, so frames from non-members are rejected by the same rules. Each step ends with `npm run test:js`, `npm run build`, `php artisan test plugins/DChat/Tests`, and CommentConvention.

## 6. Manual test (browser)

Needs three nodes (Windows, Mac, a third); without the third, mailbox and admin scenarios are only partly testable.

1. **Node storage**: create group `Uji Grup Node`, send a message, clear browser localStorage, reload: group and history return.
2. **Admin**: creator removes a member: ok. Plain member: button absent. A forged rotation from a plain member (via an old peer) is rejected.
3. **Admin moves**: sole admin leaves; the longest-standing member becomes admin on all nodes.
4. **Leave**: member leaves, history readable, composer disabled; admin sees the system message and the key rotates.
5. **Name and photo**: plain member changes both; all nodes show them.
6. **Mailbox**: node A sends a group message, then A's daemon stops. Node B (was offline) starts without opening a tab; after opening B's tab, the message from A is present.

## 7. Decisions requested

1. Node storage (package table, keys encrypted with `APP_KEY`); changes the README statement that the backend has no conversation semantics. Proposed: yes, note it in the README.
2. Small core addition: `P2pService::setDocKey` accepts `key_hex`. Proposed: yes, stays domain-blind.
3. Old groups stay open mode (no admin). Proposed: yes.
4. Rename and photo by all members (WhatsApp default); alternative admin only. Proposed: all members.
5. 30 s delay before sending mailbox copies to members without receipt. Proposed: start at 30 s, tune after testing.

## 8. Implemented (2026-11-20)

### Item 1: node storage
Pushed in `0b1457f`, not browser-tested.
- Backend: migration `dchat_groups`, model `ChatGroup` (`encrypted:array`), `GroupController` (`GET /groups`, `PUT /groups/{topic}`, `DELETE /groups/{topic}`), error `daemon_unreachable` in `lang/`. Columns `admins`, `avatar`, `left_at` were added with items 2 and 4 so no column sat unused.
- Frontend: `lib/groups.js` stamps `updatedAt` and notifies the store on every change; new `lib/groupsync.js` holds merge rules and the queue; the group store pushes to the node and merges at boot.
- Tests: `Tests/Feature/GroupStoreTest.php` (8) and `lib/__tests__/groupsync.test.js` (8). All DChat JS tests (131) pass, build clean, CommentConvention and pint pass.
- **Not done from section 1**: server-side key registration and the `key_hex` variant of `P2pService::setDocKey`. Only the group mailbox listener needs them, so they moved to item 3; until then the browser registers keys as before.

Test steps:
1. `php artisan migrate`, `npm run build`, `php artisan octane:reload`.
2. Open DChat with an existing group; DevTools `GET /api/plugins/dchat/groups` must list it (automatic migration from localStorage).
3. Create `Uji Grup Node`, send a message.
4. Delete `dchatv2.groups.*` and `dchatv2.groupsync.*` from localStorage, reload: the group reappears and old messages are readable.
5. Set Network to Offline, create `Uji Grup Antre`, go Online and reload: the group is saved on the node (queue resent) and `dchatv2.groupsync.*` is empty again.

### Item 2: admin
Pushed in `0b1457f`, not browser-tested.
- `lib/groupsys.js`: system types `create`, `promote`, `demote`, and `foldMembership` (recompute members and admins from the log, including admin handover to the longest-standing member). `applySys` for old groups ignores types other than `add`/`remove`; otherwise a `promote` in an old group would read as "remove".
- `lib/groups.js`: new groups get `admins: [creator]`, plus `patchGroup`, `isAdminMode`, `canManage`. `lib/invites.js` carries `admins`.
- Group store: `createGroup` writes `sys.create` after the group key is registered; `applyLog` replaces one-by-one application for admin groups; add, remove and key rotation check `canManage`; new action `setAdmin`; an invite for a known group is rejected unless from an admin. `sys.remove` is now written **before** the key rotates so the removed member can read it.
- Backend: column `admins` (migration `2026_11_20_130000`), validated and returned.
- UI: "Admin" label; make/revoke admin, remove, add member, resend invite only for admins (or every member in old groups); a group we were removed from shows a notice instead of the composer.
- Tests: 10 new in `groupsys.test.js`, 5 in `groupsync.test.js`, 1 in `GroupStoreTest.php`. All DChat JS tests (146) pass, build clean, CommentConvention and pint pass.
- Not yet: self-leave (`sys.leave`) is item 4.

Test steps (two nodes minimum, ideally three, all new version):
1. A creates `Uji Grup Admin` with B and C. A's member panel says "You are admin of this group". On B and C, "Admin" shows next to A and add/remove buttons are absent.
2. A makes B admin; C shows B as "Admin"; B can add members.
3. B removes C. C sees "B removed you" and a notice instead of the composer. A receives the new key from B.
4. Old groups (created before this change) stay manageable by all members.

### Item 4: leave, rename, photo
- `lib/groupsys.js`: system messages `leave`, `rename {title}`, `avatar {image}`, all from any member. `foldMembership` also returns the latest name and photo and the list of leavers.
- Group store: `leaveGroup`, `renameGroup`, `setPhoto`. After a leave, **only the longest-standing admin** rotates the key, not "the first admin who sees it" as in section 4: two admins rotating at once create different keys in the same epoch, other members reject one, and the group splits. Trigger: a `leave` newer than the group's `keyRotatedAt` (new column `key_rotated_ms`).
- Photo: `lib/avatar.js` crops to 256x256 JPEG, max 64 KB (design said 32 KB; loosened so detailed photos are not rejected). Stored in the system message itself, not under `meta:avatar`: same result, no new history read path.
- UI: "Rename group", "Change group photo", "Leave group" in the member panel; `RenameGroupDialog`; `GroupAvatar` in sidebar and header. "Delete group" sends leave first if still a member.
- Backend: migration `2026_11_20_140000` (`avatar`, `key_rotated_ms`); photo validated as an image data URL.
- Old groups (no admin) can leave, rename and change photo, but the key is not rotated automatically after a leave.

### Item 3: group mailbox
- Sender: `carryGroup` sends `gmsg` to members not seen connected, then after 30 s to members without a receipt. System messages go once.
- Recipient: `Listeners/GroupMailboxFoldListener.php`. Unlike section 3, the browser does **not** fold: mailbox events in the browser carry no `sender`, so it cannot confirm sender = author. The browser still receives the message through the doc `change` event after the server writes it.
- Core: `P2pService::setDocKeyHex` (throws on failure). Section 1 put key registration in item 1; it moved here because this listener is its only user.
- Tests: `GroupMailboxFoldTest.php` (7): key order, forged sender, non-member, unknown group, 1:1 `msg` untouched, failed key registration writes nothing, shape of system and file values.

### Combined check
DChat JS tests: 150 pass. DChat PHP tests: 49 pass; one fails (`NodeCapabilitiesTest`, no `sh` on Windows), failing before this work. Build clean, CommentConvention passes, pint passes for DChat files. `app/Services/P2pService.php` already failed pint before this change; the additions are clean.

### Combined test steps (all nodes new version)
On each node: `git pull`, `php artisan migrate`, `npm run build`, make sure `php artisan p2p:listen` is running. Then items 1 and 2 above, plus:
1. **Rename and photo**: a plain member renames to `Uji Grup Nama` and changes the photo; all nodes show both and the system messages.
2. **Leave**: C leaves; C still reads history, composer replaced by a notice. The longest-standing admin (A) rotates the key; B receives the new key from A.
3. **Mailbox**: close DChat and stop the daemon on B. A sends `Uji pesan mailbox`, then closes DChat and stops its daemon. Start B's daemon and `p2p:listen` without opening a tab, wait, then open DChat on B: A's message is present.
