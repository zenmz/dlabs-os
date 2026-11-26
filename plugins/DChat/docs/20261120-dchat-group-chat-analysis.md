# DChat group chat analysis

Risks, optimizations and missing features of group chat (2026-11-20). Stages 1-2 done (section 6); R1-R3, G-F3, G-F5, G-F6 implemented per [`20261120-group-design-phase-3-4.md`](20261120-group-design-phase-3-4.md) section 8 and pushed to `main` in `0b1457f`; not browser-tested yet. G-F8 waits for the TURN decision. Final behavior: [`../50-groups.md`](../50-groups.md). Continues [`20261120-dchat-optimization-and-features.md`](20261120-dchat-optimization-and-features.md) (F1 and F9 detailed here).

Sources read: `frontend/stores/groups.svelte.js`, `lib/groups.js`, `stores/conversations.svelte.js`, `stores/view.svelte.js`, `ThreadHeader.svelte`, `Composer.svelte`, `MessageBubble.svelte`.

## 1. How groups worked at the time

- Group list, members and keys lived only in browser localStorage (`dchatv2.groups.<endpoint_id>`).
- Group messages used only the group topic's CRDT doc: no mailbox, no transport ACK; "delivered" was a connectivity guess.
- Invites and key rotations went as 1:1 messages to each member.
- Each node kept its own member list; no single source.

## 2. Risks

| # | Risk | Direction |
|---|---|---|
| R1 (high) | Group and keys only in localStorage: clearing browser data or using another browser loses the group, and the keys, so daemon history is unreadable (the kernel holds keys in memory only). | Store list and keys node-side (DChat backend or `app/KeyVault/`), localStorage as cache. Needs an architecture decision: the README said conversations have no backend. |
| R2 | Messages stall if members are never online together (doc sync only; 1:1 uses the mailbox). | Dual-carry like 1:1: copy via mailbox to each member (N sends per message), limited to offline members. |
| R3 | No admin: anyone can remove anyone; two members can remove each other and member lists diverge. | Creator is first admin; key rotation and member changes accepted only from admins. Must stay compatible with old peers. |

## 3. Optimizations

| # | Finding | Direction |
|---|---|---|
| G-O1 | Each group read receipt walks **all** messages (`onRead`); 10 members = 9 full walks. | Walk newest to oldest, stop at the first message that person already read (read is cumulative). |
| G-O2 | `delivered` receipt per message per member: 100 messages x 10 members = ~900 extra keys; the CRDT never shrinks. | **Kept**: needed by the WhatsApp status model (G-F9). Removal proposal dropped 2026-11-20. |
| G-O3 | Every group open `registerKey` sends **all** history keys (up to 64) one by one. | Register once per session per epoch; repeat only on a new key. |
| G-O4 | Invites and rotations sent sequentially (`await` in a loop). | Send in parallel, capped (e.g. 4). |

## 4. Missing features

| # | Feature | State then | Note |
|---|---|---|---|
| G-F1 | Files, photos, voice in groups | Attachment/mic only in 1:1. | Bytes to each member over the 1:1 path; file info once in the group doc. |
| G-F2 | Add members to existing group | Only at creation; "Re-invite" resends to old members. | Old members must also learn the new member. |
| G-F3 | Leave group | "Delete group" is local only; others still count you; no rotation. | Broadcast leave; an admin rotates the key. |
| G-F4 | System messages in thread | Add/leave/remove not shown. | "X added by Y" rows, derivable from invite/rotation messages. |
| G-F5 | Rename group, photo | Name fixed at creation. | Store in the group doc so it syncs. |
| G-F6 | Group admin | None. | See R3. |
| G-F7 | `@all` mention | Per-person only. | Text convention, no wire change. |
| G-F8 | Group call/video | 1:1 only. | Waits for stable 1:1 calls and the TURN decision. |
| G-F9 | WhatsApp-style status and "Message info" | Double grey tick after **one** member received; "Read N/M" existed, "who received" did not. | Section 4a. |

### 4a. Group message status model (G-F9)

Agreed 2026-11-20:

| Mark | Meaning |
|---|---|
| One tick | Message left the sender's device. |
| Double grey | **All** other members received. |
| Blue | **All** other members read. |

Own messages get a **Message info** menu: **Read by** and **Delivered to**; a reader counts as received and appears only under "Read by".

Already in code: per-member `delivered` receipts are in the group doc and `crdtHistory()` collects them (`receipts[...].delivered`), just not stored on the message; the blue rule is correct (`onRead`); the "Read N/M" popover (`readerRows`) exists.

Changes, all frontend, no wire change:
1. Store `deliveredBy` per message, from history (`crdtHistory`) and live receipt events (`onReceiptChange`).
2. Group double grey only when `deliveredBy ∪ readBy` covers all other members. 1:1 unchanged.
3. Replace the "Read N/M" popover with **Message info**.

Open: per-member read/delivered **time**. Receipts store only status. Check whether the daemon keeps doc entry write time; otherwise adding time to the receipt value changes the wire and must stay compatible with old peers that write plain strings.

Consequence: the group doc grows with messages x members (G-O2), the price of "delivered to whom".

## 5. Recommended order

1. G-F1 files in groups (most visible, existing path).
2. G-F2 add members + G-F4 system messages.
3. G-O1, G-O3, G-O4, G-F7, G-F9: frontend only, no wire change.
4. Need a decision first: R1, R3/G-F6, R2, and receipt times in G-F9; then G-F3 and G-F5 (depend on admin).

## 6. Done (2026-11-20)

Pushed in `0b1457f`; build clean, all JS unit tests pass, tested by the owner on 2026-11-23, OK.

| # | Result |
|---|---|
| G-F1 | Attachment, mic and drag-drop active in groups. Bytes to each member over the 1:1 path (max 3 parallel); toast reports how many received online or failed. |
| G-F2 | Add-member button in the group header opens a contact picker; "Resend invite" moved to the member panel. |
| G-F4 | Centered system messages ("You added Ani", "Budi removed Cici"), no unread, no receipts. |
| G-F7 | `@all` in the group mention menu, highlighted in the bubble, triggers a mention badge for all members. |
| G-F9 | WhatsApp status + Message info. History now records recipients per message and cumulative read; before, old messages were not counted as read after reload and a message turned blue when one person read it. |
| G-O1 | Read receipt stops at the first message that person already read. |
| G-O3 | Group keys registered once per session; cache cleared whenever the daemon comes back online (kernel keeps keys in memory). One new key = re-register all keys so encryption order stays correct. |
| G-O4 | Invites and rotation keys sent in parallel (max 4). |

Limits:
- File bytes to a member who is **not a contact** of the sender may be refused by the daemon (blob pull/send only for known contacts); check non-contact members in tests.
- System messages are accepted from any member, as loose as the old remove rule; admin restriction waits for R3.

Test steps:
1. 3-peer group: send photo, document, voice; all appear on the other two, including a peer offline at send time.
2. Add a 4th peer: old peers see "X added Y" and Y in the member panel; Y gets the invite and reads history.
3. Send a message: double grey only after all received, blue after all read; "N/M read" opens Message info; status persists after reload.
4. Send `@all`: every member gets a mention badge.
5. Remove one member: "X removed Y" appears for the remaining members.
