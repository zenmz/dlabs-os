# DChat package transfer

Offering an installed package to another node through a conversation; the receiver decides each delivery. Read before touching `Support/DChatMailbox.php`, `dchat_package_jobs` or the card UI. Only part of DChat with a backend.

## Model

- **One owner, several nodes.** Nodes recognize each other by `endpoint_id` for transfer and sync. The platform stays single-user with no accounts, so a screenless VPS/home node is managed from the main desktop without a public SSH shell. "Who may install here" is answered by access to the node itself.
- Native DChat capability (`plugins/DChat/`), no external package intermediary.

## Per-delivery acceptance

No "manager" role, no permanent global permission. An incoming offer only creates a `dchat_package_jobs` row `offered`; only the button on this machine's card moves it. Bytes are not sent until `accept`, so large payloads never hit local disk before approval.

The card shows name, version, size and the **installed version to be overwritten**. Replacing reads "Replace" and requires typing the package slug.

**Single exception**, enabled only on that machine: `dchat_auto_senders` installs deliveries from listed endpoints without asking (a screenless node has nobody to click).

```bash
php artisan dchat:auto-accept              # list trusted senders
php artisan dchat:auto-accept {endpoint}   # enable
php artisan dchat:auto-accept {endpoint} --remove
```

Idle-offer caps: **3 per sender, 20 total**, expire after **7 days**; rejected/expired offers are answered with the reason (else the sender hangs in `offered`).

## Bytes wait for acceptance

```
install-request (metadata + sha256) -> install-accept -> install-ready (bytes pushed) -> install-result
```

The zip waits in `storage/app/dchat/offers/`. Daemon `POST /blobs` writes a local copy then streams, and a pinned blob is immune to TTL/LRU (`daemons/p2p/src/blob_store.rs`), so pushing with the offer would land 64 MB before any decision. The hash is registered in `PinnedBlobRegistry` (`Support/PushedBlobs.php`) once bytes are in the blob store (`sent`/`installing`) and released when the delivery stops moving (bytes are not deleted). Cap **64 MB**, **no resume**; larger packages are rejected up front with the numbers.

## Mailbox protocol (`Support/DChatMailbox.php`)

Same mailbox `app` (`dchat`) as conversations; `msg_type` separates them (`Listeners/PackageTransferListener.php` vs `App\Listeners\MailboxMessageFoldListener`).

| `msg_type` | Direction | Effect at receiver |
|---|---|---|
| `install-request` | offerer → node | row `offered`; nothing installed |
| `install-accept` | node → offerer | offerer pushes bytes, sends `install-ready` |
| `install-decline` | node → offerer | marked `declined`, artifact removed |
| `install-ready` | offerer → node | only if ALREADY `accepted` here ⇒ queues `InstallPushedPackageJob`; otherwise ignored |
| `install-result` | node → offerer | job state moves; pin released |

- Mailbox `id` is unique per **event** (all derive from a fresh `job_id`): kernel `(app,id)` dedupe silently drops repeats.
- The frame `sender` is proof (kernel `verify_signature` + proxy rejects `from != wire.sender`); match on it, never on payload.
- Un-updated peers use legacy app `dnode`; they get an **explicit rejection reply**, not silence.

## Prerequisite: mutual contacts

Kernel gate is `ContactStore::is_known(wire.sender)` at the receiver, and `POST /mailbox/send` needs the receiver's `enc_pubkey`. Both nodes must be in each other's directory (true if you can chat). Symptom otherwise: the offer never arrives. Check `GET /crdt/contacts` on both daemons for `enc_pubkey` set, not `null`. In the Docker harness `docker compose down -v` drops identity and directory.

## Install path

`InstallPushedPackageJob` → `PluginPackager::import()` → `RebuildAssetsJob`: the same path as `plugin:install`/DSystem (traversal/symlink guards, slug binding, `compat.min_kernel`, staging + rollback). **No second install path.** It is a job because the listener sits inside the `p2p:listen` SSE connection and one blob pull can take 30 s per read.

Rejections, checked at the receiver:

| Rejected | Why |
|---|---|
| Overwriting a `"protected": true` package | Read from the **installed** manifest; the zip flag is sender-controlled |
| Manifest `slug` differs from announced | Announcement and bytes must agree |
| sha256 mismatch | Re-checked right before opening the zip; the stored→opened gap is a tamper window |
| Daemon package, node without a runner | Installs but the daemon never starts |
| Frontend package, node without npm | Bundle never forms, window opens empty |

## Node capabilities (`Support/NodeCapabilities.php`)

Reported by `GET /self`: `kernel_version`, `frontend_build` (has `npm`), `daemon_runner` (`Runner::terpasang()` or `launchctl`), `os`.

## Endpoints

Prefix `api/plugins/dchat` (`browser.origin` guard; no route-model binding).

| Method | Path | Purpose |
|---|---|---|
| GET | `/self` | endpoint id + capabilities |
| GET | `/packages` | installed packages, offerable or not |
| POST | `/offers` | offer one package to one node (no bytes yet) |
| GET | `/jobs` | last 50; `?direction=`, `?peer=` |
| GET | `/jobs/{jobId}` | one delivery (card source) |
| POST | `/jobs/{jobId}/accept` | accept |
| POST | `/jobs/{jobId}/decline` | decline |
| GET/POST | `/auto-senders` | list / enable |
| DELETE | `/auto-senders/{endpointId}` | revoke |

Errors: `{message,key,params}` (`App\Support\ApiMessage`); catalogs `lang/{en,id}/errors.php`, mirrored to `frontend/lang/*.json`.

## Card UI

`components/PackageOfferCard.svelte` (rendered by `MessageBubble.svelte`), `SendPackageButton.svelte` (1:1 header), `PackagePickerDialog.svelte`.

Only a pointer flows in the message: sentinel `dlabsos:card:{"kind":"dchat.package-offer","ref":"..."}` (`frontend/lib/card.js`). Content is read from `GET /jobs/{ref}` on each machine (a doc value is a peer's claim). A sentinel, not a new doc shape, because `MailboxMessageFoldListener` folds two shapes; a third becomes empty text on the mailbox path and old peers. The parser still accepts `dnode.package-offer`. The group invite card does not use this mechanism (`dchat:invite:` must stay identical for interop).

## Limits

- No timing guarantee: at-least-once mailbox; a dead node receives on return.
- The offerer must be online at accept time (bytes pushed then).
- Install triggers `RebuildAssetsJob` (`npm run build` + `octane:reload`); the window appears after a page reload.
- `install-result` carries `reason` as text translated at the producing node (its locale, not the reader's).
- Processing failures do not hold the ack: `p2p:listen` acks if `event()` does not throw and this listener swallows its errors; real state is in `dchat_package_jobs`.
