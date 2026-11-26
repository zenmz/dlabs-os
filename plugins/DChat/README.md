# DChat

P2P chat between DLabsOS nodes on top of the generic `ctx.p2p` pipe (kernel docs: [`70-p2p/`](../../docs/00-reference/50-workspace/70-p2p/README.md)). The p2p daemon knows nothing about chat. Read for package facts, wire contract and client architecture.

| Doc | Covers |
|---|---|
| [`10-messaging.md`](10-messaging.md) | Replies, reactions, receipts, dual-carry, history window, deletion, delete for everyone, forwarding, notifications, encryption, mentions, voice/media, invites |
| [`50-groups.md`](50-groups.md) | Group admins, system messages, leave/rename/photo, group mailbox (`gmsg`), node-side storage |
| [`20-package-transfer.md`](20-package-transfer.md) | Sending/receiving packages (only part with a backend) |
| [`30-cards.md`](30-cards.md) | Chat cards, `ctx.args.share` |
| [`40-calls-and-media.md`](40-calls-and-media.md) | Calls, screen share, PiP, secure context, HTTPS/TURN |
| [`docs/README.md`](docs/README.md) | Manual QA scenarios and findings (YAML) |

## Package facts

- **Protected** (`"protected": true`): merged into core, cannot be uninstalled; P2P messaging must exist on every fresh install.
- **Frontend** `frontend/`: `App.svelte`, `stores/`, `lib/` (pure), `components/`, `service.js` (p2p seam). `components/PeerMap.svelte` is a separate window (`ctx.args.view === 'peer-map'`, `@xyflow/svelte` + `d3-force`): star graph from the local viewpoint, edge lit when contact is in `onlinePeers`.
- **Backend** (flat PHP, for package transfer and the node copy of groups with their keys, see [`50-groups.md`](50-groups.md)): `routes.php`, `Http/`, `Models/`, `Support/`, `Jobs/`, `Listeners/`, `Console/`, `database/migrations/`, `lang/`. Message content has no backend or table: it goes through `ctx.p2p` + `/api/p2p/*` and the daemon CRDT store (`doc()`).
- Server-side offline fold is `Listeners/MailboxMessageFoldListener` (1:1 `msg`), registered in `DChatServiceProvider` next to `GroupMailboxFoldListener`.
- Notifications: `frontend/boot.js` (manifest `"boot": true`) runs `notify/messages.js` and `notify/calls.js` while the window is closed and sends through `ctx.notify`; a notification click opens the window with `args.topic`.

## Wire contract (MUST be preserved)

Shared with other peers and the server-side fold; changes break interop and corrupt history.

| Item | Value |
|---|---|
| Mailbox app | `dchat` |
| Message key | `msg:{author}:{ts}` = `{text, replyTo, origin, file?, edited?}`, or `{deleted: true, origin}` after the author deletes it |
| Reaction key | `react:{msgAuthor}:{msgTs}:{reactor}` = emoji |
| Receipt key | `receipt:{reader}:{msgAuthor}:{msgTs}` = `delivered\|read` |
| Edit key | `edit:{msgAuthor}:{msgTs}` = `{text, at}`; wins over `msg:` text |
| Delete key | `del:{msgAuthor}:{msgTs}` = `{by}`; honored when `by` is the author or a group admin |
| 1:1 topic | `sha256(sorted endpoint_id pair)` |
| Group topic | 32 random bytes |
| Group mailbox type | `gmsg` (id `{author}:{ts}`) |
| System message | `sys: {type, members}` in `msg:` value |
| Sentinels | `dchat:invite:<base64>`, `dchat:groupkey:`, `@[endpoint_id]`, `dchat-voice-<ms>.webm` |

Unit tests: `lib/__tests__/` (`npm run test:js`).

## Client architecture

| Store (`stores/`) | Role |
|---|---|
| `identity.svelte.js` | myId, nickname, delegate |
| `presence.svelte.js` | onlinePeers, pinLinks, auto-connect, `contactStatus` |
| `contacts.svelte.js` | directory, known-list, 1:1 topic, inbound surfacing |
| `groups.svelte.js` | group lifecycle + invites |
| `conversations.svelte.js` | **engine**: thread/receipt/status/send/edit/reaction/file/join (most sensitive) |
| `view.svelte.js` | ephemeral UI + orchestration |
| `focus.svelte.js` | window focus for honest read receipts |
| `index.js` | ordered boot, `wireEvents`, teardown |
| `facade.js` | `chat` facade, **zero logic** |

Styling via `--dlabsos-*` tokens (`dchat.css`, class prefix `dcv-`).

## Behavior notes

- **Auto-join**: `joinAllKnown()` joins all known conversations at boot and on `addContact`/`createGroup`/`acceptInvite`. The daemon also resubscribes topics with on-disk history at boot ([`30-doc-fabric.md`](../../docs/00-reference/50-workspace/70-p2p/30-doc-fabric.md)).
- **Contacts**: added by 64-hex `endpoint_id`. Dialog sources, all ending in `addContact()`: mDNS neighbors (`lan.neighbors()`, auto **trusted**), online handle (`presence.search()`), global directory (`contacts.search()`; [`20-contacts-directory.md`](../../docs/00-reference/50-workspace/70-p2p/20-contacts-directory.md)). Only mDNS marks trusted; others are exist-only. A contact QR can be pasted or picked as an image in the dialog; own QR is in Settings. No camera scan.
- **Sidebar** shows only active contacts (`knownContactIds`, per-identity localStorage); the rest are reachable via dialog search.
- **Files**: `ctx.p2p.sendFile`. Offline recipient: daemon stores bytes first, returns `{queued:true, id}`; recipient pulls (`svc.pullFile` → `POST /blobs/pull`) on sender presence (`ensureBlob`), during server fold, or via the "waiting for sender · retry" button. Custody: daemon also deposits an encrypted copy with up to 3 contacts (`custody.rs`); custodians cannot read content or filename, nor swap it. Contract: [`10-transport-api.md`](../../docs/00-reference/50-workspace/70-p2p/10-transport-api.md).
- **Package send/receive** is native to DChat: [`20-package-transfer.md`](20-package-transfer.md). **Calls**: [`40-calls-and-media.md`](40-calls-and-media.md).

## Trust model

Messages are **not signed** (unlike kernel `mailbox`/`feed`); `author` is self-asserted, so a peer on a topic could forge it. Accepted: single-user platform, contacts are chosen. Contact names are self-asserted (`nickname`; private override `local_name`). Real identity comes from the iroh handshake.

## Local storage

Per-identity localStorage: `dchatv2.known.*`, `dchatv2.groups.*` (cache of the node copy), `dchatv2.groupsync.*` (groups not yet pushed to node), `dchatv2.flags.*` (only `muted`); `dchatv2.shared` (share nonces, global). Keep the `dchatv2.` prefix: `dchat.*` holds the old plugin's state and is read once as a seed when empty. 1:1 conversations also surface from the CRDT doc via `surfaceOfflineDocs()`.

## Intentionally absent

Conversation archive, favorites/pins (auto-connect pin stays), starred messages, history export, Appearance and Storage settings. `SettingsDialog` sections: Profile · Account · Privacy · Notifications · About. Sidebar chips: All · Unread · Groups. Only conversation flag: `muted`.

## Status

- Voice/video/screen verified on VPS kemenpora-dev (2 peers, ICE `direct`); "Beta" badge stays on `CallPanel` (relay/TURN not broadly tested).
- Production cut-over `php artisan daemon:sync --slug=p2p` is manual.
- Caddy HTTPS by IP not verified in a browser (tested via `curl -k`).

## Verification

```bash
php artisan test plugins/DChat/Tests   # package-transfer backend
npm run test:js                        # pure lib/ tests
npm run build                          # must be clean
php artisan octane:reload              # required after build
```

End-to-end (send/receive/receipt) needs the multi-peer VPS harness or two LAN machines. Browser verification is allowed.
