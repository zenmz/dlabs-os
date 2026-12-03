# R4: DNote and DSpec parity (DN0-DN4, DS1-DS2)

## DNote

Upstream: `plugins/DNote` remote `upstream` (`git.dlabs.id/dlabs-os/DNote`, push disabled), ref `upstream/main` (`376a6e7`). Last ported: `e62d6d5` (Notion-style nested pages, Rust guest `src/lib.rs`, migration `0001_baseline.sql`). New: `9f7e178`, `d92cd2f`, `ecf6d6c`, `c1d71ca` (plus merges). Upstream routes: 22; Rust: 12 (the 10 teamspace and contact routes are missing). Upstream tests: `Tests/Feature/{TeamspaceTest,TeamspaceAssetsTest}.php` and the earlier page tests.

Package build: `CARGO_TARGET_DIR=target/wasm-dnote cargo build --release --target wasm32-wasip2 --manifest-path plugins/DNote/Cargo.toml`, copy the `.wasm` to `plugins/DNote/server/backend.wasm`, remove the target dir. Frontend: `node scripts/build-package-frontend.mjs plugins/DNote`. Split `src/lib.rs` (973 lines) into modules (`pages.rs`, `teamspaces.rs`, `sync.rs`, `assets.rs`) in DN1 instead of growing it.

### DN0 The page title reads as a heading
- **Status:** done
- **Upstream:** `9f7e178`: `frontend/components/PageView.svelte`.
- **Change:** port the title hunk only (the file converges in DN4).
- **Verify:** screenshot: the title is a plain heading, not a glass input.

### DN1 Teamspaces shared with teammates across nodes
- **Status:** done
- **Depends on:** R1.1.
- **Upstream:** `d92cd2f`: migrations `2026_11_30_100000_create_dnote_teamspaces_tables.php`, `2026_11_30_100001_add_teamspace_columns_to_dnote_pages_table.php`; `Models/{Teamspace,TeamspaceMember,Page}.php`; `Http/Controllers/{TeamspaceController,ContactController,PageController}.php`; `Support/{TeamspaceSharing,TeamspaceJoin,TeamspaceDoc,PageSync,SyncMailbox,Mirror,LocalNode,KeyedException}.php`; `Listeners/{DNoteSyncMailboxListener,DNoteDocListener}.php`; `Observers/PagePushObserver.php`; `Console/Commands/TeamspacesSyncCommand.php`; `lang/{en,id}/errors.php`; frontend `App.svelte`, `api.js`, `components/MembersDialog.svelte`, `lib/teamspaces.js` (+ test), `lib/tree.js`.
- **Rust target:** `plugins/DNote/src/{teamspaces,sync}.rs`, migrations `server/migrations/0002_teamspaces.sql`, `0003_page_teamspace_columns.sql`; `p2p.inbound` handler for mailbox frames (invite/accept/decline/leave) and doc `change` frames (`fold`); `doc-join`, `doc-put-many`, `doc-delete`, `doc-entries` from R1.1; contacts from the host contact list (the same source DChat uses).
- **Change:** routes `GET/POST /teamspaces`, `PUT/DELETE /teamspaces/{id}`, `POST /teamspaces/{id}/{accept,decline,leave,members}`, `DELETE /teamspaces/{id}/members/{endpoint}`, `GET /contacts`, with upstream validation and error keys (`errors.php`). Topic naming exactly as `TeamspaceDoc` (`sha256("dnote:"+uid)`, keys `space`, `page:<uid>`, `y:<uid>:<endpoint>`) so a Rust node and a Laravel node share teamspaces. `TeamspacesSyncCommand` becomes a guest job that reconciles every joined teamspace on boot.
- **Tests to port:** `TeamspaceTest` (all cases that do not need a second real node; fake the peer through the SDK testing doc store), `teamspaces.test.js`.
- **Verify:** routes present (`pnpm parity --package DNote`); DNote Rust tests; two-node check (Docker harness or two dev profiles): create a teamspace, invite, accept, a page created on A appears on B.

### DN2 Realtime co-editing with Yjs
- **Status:** done
- **Depends on:** DN1, K8 (Yjs and Tiptap collaboration packages in the core `package.json`).
- **Upstream:** `ecf6d6c`: migration `2026_11_30_200000_create_dnote_page_ystates_table.php`, `Models/PageYState.php`, `PageController`/`TeamspaceController` Y-state fields, `Support/{PageSync,TeamspaceDoc,TeamspaceSharing}.php` (`storeYState`, `YSTATE_MAX` 8 MiB); frontend `lib/{collab,live,editor,teamspaces}.js` (+ `collab.test.js`, `live.test.js`), `components/PageView.svelte`, `App.svelte`, catalogs.
- **Rust target:** migration `0004_page_ystates.sql`, `src/sync.rs`; the live channel is the kernel `ctx.p2p.topic(id).subscribe('ephemeral', members)` that `resources/js/kernel/p2p/client.js` already has.
- **Change:** store and publish each node's Y-state under `y:<page>:<endpoint>` with the 8 MiB guard; open editors exchange updates over the ephemeral live topic `sha256("dnote-live:"+uid)`.
- **Tests to port:** the Y-state cases of `TeamspaceTest`; `collab.test.js`, `live.test.js`.
- **Verify:** DNote Rust and JS tests; two browser tabs on two nodes type in the same page and see each other's text and cursor.

### DN3 Images in teamspace pages over P2P blobs
- **Status:** done
- **Depends on:** DN1.
- **Upstream:** `c1d71ca`: `Support/TeamspaceAssets.php`, `Jobs/FetchTeamspaceAsset.php`, `Http/Controllers/{AssetController,PageController}.php`, `Support/PageSync.php`; frontend `lib/imageRetry.js` (+ test), `lib/editor.js`, `components/PageView.svelte`.
- **Rust target:** `src/assets.rs` using `p2p::blob::{put,send,pull,has,mime,pin}`; a guest job for fetching missing blobs with upstream retry timing.
- **Tests to port:** `TeamspaceAssetsTest`, `imageRetry.test.js`.
- **Verify:** DNote tests; an image pasted on node A renders on node B after the blob arrives (placeholder, then image).

### DN4 Frontend, catalogs and manifest convergence
- **Status:** done
- **Depends on:** DN0-DN3.
- **Change:** copy every differing file under `frontend/` (not `dist/`); manifest `version` `0.2.0` and the new `description`; Rust runtime keys (`frontend`, `permissions` including `p2p`/`bus`, `extensions`) live in `manifest.json` alongside upstream keys (`MANIFEST_KEYS` passes cleanly). Moved the upstream README teamspace section into `plugins/DNote/docs/teamspaces.md`.
- **Verify:** `pnpm parity --package DNote` exits 0; DNote Rust and JS tests.

## DSpec

Upstream: `plugins/DSpec` remote `origin`, ref `origin/main` (`0763e5f`). Last ported: `2c7b48c`. Routes: at parity (101 upstream, 102 Rust; `POST /projects/{project}/returned-files` is Rust-only and documented in S6.x). Frontend: `components/ChartsEditorDialog.svelte` and `frontend/lang/{en,id}.json` differ.

### DS1 Local display name read from the settings store
- **Status:** done
- **Upstream:** `cdf697b`: members code reads the local display name from the settings store instead of `.env`/config.
- **Rust target:** `plugins/DSpec/src/` members code; the Rust host's display-name source (the same one DChat and DProject use for "who am I").
- **Tests to port:** the changed members test.
- **Verify:** DSpec tests; the member list shows the name set in DSystem.

### DS2 SRS docs and frontend convergence
- **Status:** done
- **Upstream:** `9139e76` (SRS `docs/srs/dlabs-os/**`: system operations, settings replacing `.env`, DataRoot, per-package storage, encryption, `fr-43..53`, `nfr-17..19` — note: system-volume/encrypted-storage/settings-recovery foundation parts are documented here as the sample SRS shipped with DSpec and remain outside the Rust runtime until their own kernel tasks); `ChartsEditorDialog.svelte`, catalogs.
- **Change:** copy the SRS files into `plugins/DSpec/docs/srs/dlabs-os/` as-is (they are the spec DSpec ships as a sample; mark the foundation parts the Rust port lacks in the plan, not in the SRS); copy the dialog and catalogs.
- **Verify:** `pnpm parity --package DSpec` exits 0; DSpec tests; `node scripts/build-package-frontend.mjs plugins/DSpec`.
