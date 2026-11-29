# Upstream sync: core platform (S3)

Port the core platform fixes: installer slug guard, package runtime refresh, KeyVault unlock throttle, commerce order state, process env, release pipeline and reference docs. Rules, ranges and priority: [README](README.md).

### S3.1 Installer refuses to overwrite a folder that holds another or a protected package
- **Status:** done
- **Upstream:** c98e19d. `app/Support/PluginPackager.php:104-106,234-248` adds `assertTargetBelongsToSlug()`, which runs before the `--force` check. It reads `{target}/manifest.json` and refuses when the manifest is protected (`ProtectedPackage::fromManifest`, `app/Support/ProtectedPackage.php:12-15`) or when its `slug` differs from the archive slug. The error text is `Folder {X} holds package "{slug}"; "{new}" cannot replace it.` Tests: `tests/Feature/Plugins/PluginPackagerInstallSafetyTest.php:316-335` (`test_force_never_replaces_a_different_or_protected_package`).
- **Rust target:** `crates/dlabs-plugin-host/src/installer.rs` (`install`, lines 821-860; `PackageError` at line 29). Test file: `crates/dlabs-plugin-host/tests/installer_test.rs`.
- **Change:**
  - Add `PackageError::FolderOwnedByOther { folder, installed_slug, slug }` with the message `Folder {folder} holds package "{installed_slug}"; "{slug}" cannot replace it.`
  - Add the check after `target_dir` is computed (line 854) and before staging. It must read `target_dir/manifest.json`. Refuse when that manifest's `slug` differs from `archive.slug` or when it has `"protected": true` (same slug included). Nothing may be written before the refusal.
  - Today the only guard is `find_installed(slug)` + `is_builtin` (line 828). That looks up by the incoming slug, so a package with a different slug whose `name`/`backend` maps to an existing folder (e.g. slug `d-market` → folder `DMarket`) replaces that folder silently.
  - Make the check portable. Also scan `target_base` entries whose names equal `folder_name` case-insensitively with `-`/`_` removed, and apply the same rule. A tree built on case-sensitive Linux must not hold a clash that a macOS or Windows copy would merge.
  - HTTP error path: `crates/dlabs-http/src/packages/mod.rs:396-433` already maps errors through `install_error` (400). No new route.
  - Do not port `assertSafeFolderName` (folder name must equal the slug with `-`/`_` removed) without a decision: see Notes.
- **Tests to port:** from `test_force_never_replaces_a_different_or_protected_package`, add `install_refuses_folder_owned_by_other_or_protected` to `installer_test.rs`. Fixtures: `plugins/DMarket` holding `{slug:"dmarket", protected:true}` and `plugins/Foo` holding `{slug:"f-oo"}`. Install `{slug:"d-market", backend:"DMarket"}` and `{slug:"foo", backend:"Foo"}` with `force: true`. Both must fail with the new error, and both existing manifests must be unchanged. Also add a same-slug upgrade that still succeeds (the existing case in `shared_root_refuses_replacing_a_protected_package` covers part of this).
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-plugin-host --test installer_test`

### S3.2 In-process package runtime refresh after install, uninstall and update
- **Status:** done. Unowned mailbox frames stay un-acked (`P2pInbound::has_owner`), `AppState::package_refresh` wakes the drain right after a load or unload, and the HTTP install/uninstall/transfer paths publish `PluginChanged` only after the backend loaded or unloaded. The installer no longer publishes (its `event_bus` option is gone), so every caller owns the ordering
- **Upstream:** bc3a9c1.
  - `app/Support/PluginLifecycle.php:25-29`: after `daemon:sync`, run `p2p:listen-reload` then `queue:restart`, then `octane:reload`. All three are optional. `PluginChanged` is dispatched only after every step (line 66).
  - `app/Support/Daemon/ResidentProcess.php`: the problem it fixes is that a resident `p2p:listen` booted before the package existed drains and ACKs its frames with no handler.
- **Rust target:** `crates/dlabs-http/src/plugin_runtime.rs` (`P2pInbound`, lines 237-460; `start_package_runtime`, line 207), `crates/dlabs-http/src/packages/mod.rs` (install 396-433, uninstall 448-472, updates apply 604-620), `crates/dlabs-http/src/package_admin.rs:231-242`, `crates/dlabs-http/src/router.rs` (`AppState`, line 28), `crates/dlabs-plugin-host/src/installer.rs` (lines 934-942, 1004-1011).
- **Change:**
  - **queue:restart is n/a.** The package job worker resolves the guest on every job through the live manager (`PackageJobHandler`, `crates/dlabs-plugin-host/src/dispatch.rs:160-196`). New and unloaded packages take effect with no restart.
  - **octane:reload is n/a.** Axum serves the rebuilt `public/build` straight from disk.
  - **Do not ack frames no one owns.** In `P2pInbound::handle`, a `mailbox` frame whose `app` is not in `manager.mailbox_apps()`, not `workflow_relay::DAGENT_APP`, and not in `agent_mesh::mailbox_apps()` must return `false` without `mailbox_inbox_ack`.
    - Today `dispatch_p2p_frame` returns `Ok(0)` for zero owners (`dispatch.rs:93-117`), and `handle` then acks. That is the upstream bug: a frame arriving between the file move and `load_package_backend`, or for a package loaded later, is lost.
    - The frame stays in the node inbox, and the next `drain()` delivers it once the app has an owner.
  - **Immediate refresh.**
    - Add `pub package_refresh: Arc<tokio::sync::Notify>` to `AppState`.
    - `P2pInbound::run` gains a third `select!` arm: `notified() => self.drain().await`. That re-lists the inbox for the new apps and runs `sync_feeds()`, which does the feed subscribe and catch-up. Today this waits for the 60 s ticker (`INBOX_DRAIN_EVERY`, line 222).
    - Call `notify_one()` after `load_package_backend` / `unload_package` in `install_package`, `uninstall_package`, `HostPackageAdmin::install` and `dsystem_updates_apply`.
  - **Ordering.** Move the `PluginChanged` publish out of `PackageInstaller::install/uninstall` and into the callers, after the backend is loaded or unloaded. This matches upstream, which dispatches after the rebuild. Pass `event_bus: None` in `InstallOptions` from callers that publish themselves, or drop the field. Migrate every caller: HTTP, `package_admin`, `apps/server/src/package_cli.rs:246,322`, and `installer_test.rs:213,380`.
  - **Upgrade that drops the backend.** When `load_package_backend` returns `Ok(None)` on `was_upgrade`, call `manager.unload_package(slug)` so the old wasm stops answering.
- **Tests to port:**
  - `test_package_rebuild_reloads_workers_after_migrations_and_before_octane` → `crates/dlabs-http/tests/dmarket_plugin_test.rs` (next to the existing `P2pInbound` test at line 907).
    - (a) A live mailbox frame for an unloaded app is not acked; after the package loads, `drain()` delivers it once.
    - (b) `package_refresh.notify_one()` triggers a drain without waiting for the ticker.
  - In `packages_test.rs`: `PluginChanged` is received only after `backend_loaded` is true.
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-http --test dmarket_plugin_test`, `cargo test -p dlabs-http --test packages_test`, `cargo test -p dlabs-plugin-host --test installer_test`

### S3.3 Out-of-process reload: `dlabs-server p2p reload` and CLI install/uninstall/update reach the running server
- **Status:** done. `POST /api/packages/reload` (alias `/api/plugins/dsystem/reload`) rescans the roots, loads new guests, unloads removed ones and answers `{ok, loaded, unloaded, failed}`; `p2p_cli::reload_listener` posts to it by core port (no server → "skipped", exit 0; non-2xx or a failed slug → exit 1), and `package install`/`uninstall` plus `update rebuild` call it
- **Upstream:** bc3a9c1.
  - `app/Console/Commands/P2pListenReload.php`: when no runner holds the process, it prints `no runner holds p2p:listen ... skipped.` and exits 0. A failed restart exits non-zero.
  - `ResidentProcess.php`: drunnerd unit (with `Runner::action(..., timeout: 60)`), then launchd, then supervisor (container only).
  - `Runner.php:142`: `action()` gains a `timeout` parameter.
  - `tests/Feature/Daemon/ResidentProcessTest.php`.
- **Rust target:** `apps/server/src/p2p_cli.rs:48-62`, `apps/server/src/package_cli.rs:246-276,322-334`, `apps/server/src/update_cli.rs:243`, `crates/dlabs-http/src/router.rs`, `crates/dlabs-http/src/packages/mod.rs`.
- **Change:**
  - `reload_listener()` is a fake: it prints and returns `Ok(())` (`p2p_cli.rs:48-62`). Replace it.
  - The P2P node and job worker live inside the `dlabs-server` / `dlabs-os` process. So "restart p2p:listen" means asking that process to reload its packages. launchd, supervisor and drunnerd lookups are n/a.
  - **New route** `POST /api/packages/reload` (alias `/api/plugins/dsystem/reload`).
    - Rescan `PackageRoots`. Call `load_package_backend` for every enabled package dir (same loop as `initialize_plugin_host`, `plugin_runtime.rs:118-127`). Call `unload_package` for loaded slugs whose dir is gone or disabled.
    - Then `package_refresh.notify_one()` and publish `PluginChanged{action:"reloaded"}`.
    - Response: `200 {"ok":true,"loaded":[slug...],"unloaded":[slug...],"failed":[{"slug","error"}]}`.
  - **CLI.** `reload_listener()` becomes async. It POSTs to `http://127.0.0.1:{config.ports.core}/api/packages/reload` with a timeout of about 60 s.
    - Connection refused: print `p2p:listen-reload — no running DLabsOS server on this machine, skipped.` and return `Ok`.
    - Non-2xx or `failed` not empty: print `p2p:listen-reload — reload failed: …` and return `Err` (exit 1).
  - Call it after a successful `package install` and `package uninstall` in `package_cli.rs`, and keep the call in `update_cli::run_rebuild`. `RunnerClient::action` timeout is n/a, since no drunnerd unit hosts the listener.
  - **Docs.**
    - `docs/00-reference/50-workspace/70-p2p/40-mailbox.md:35`: rewrite the PHP paragraph to describe the in-process rule (unowned frames stay un-acked, plus the refresh after install).
    - `docs/00-reference/30-runtime-paths.md`: add the Rust version of upstream's "Long-running processes …" paragraph.
    - `docs/00-reference/80-updates.md:40`: drop `PluginLifecycle::rebuild`, `octane:reload` and `p2p:listen-reload`.
- **Tests to port:**
  - `ResidentProcessTest::test_a_failed_restart_fails_the_command_but_no_runner_does_not` → `apps/server/tests/core_commands_test.rs`.
    - No listener on the port: exit 0 and "skipped".
    - Test server answering 500: exit 1 and "reload failed".
  - The route goes in `crates/dlabs-http/tests/packages_test.rs`: write a package dir after boot, `POST /api/packages/reload`, and assert it is in `loaded`. Remove the dir, reload, and assert it is in `unloaded`.
  - The drunnerd, launchd and supervisor cases are n/a.
- **Depends on:** S3.2
- **Verify:** `cargo test -p dlabs-server --test core_commands_test`, `cargo test -p dlabs-server --test package_cli_test`, `cargo test -p dlabs-http --test packages_test`

### S3.4 Typed signer-unlock throttle error
- **Status:** done. `KeyVaultError::Throttled { seconds }` replaces the prefixed `Vault(..)` message; the guest capability answers `Ok(None)` for `DecryptionFailed` and `PublicKeyMismatch` and `Err` for the throttle. Tests: `crates/dlabs-keyvault/tests/hot_vault_test.rs`, `crates/dlabs-plugin-host/tests/keyvault_throttle_test.rs`
- **Upstream:** ee04d4d.
  - New `app/KeyVault/UnlockThrottledException.php`.
  - `HotKeyVault::unlock()` (`app/KeyVault/HotKeyVault.php:49-70`) throws it with `Too many failed attempts; try again in {N} seconds.` while the back-off runs. It is distinct from `EnvelopeDecryptionException`, so `UnlocksRoleKey` (`app/KeyVault/UnlocksRoleKey.php:27-31`) keeps returning `null` only for a wrong passphrase.
  - `tests/Unit/KeyVault/HotKeyVaultTest.php:116-131`.
- **Rust target:** `crates/dlabs-keyvault/src/error.rs`, `crates/dlabs-keyvault/src/hot_vault.rs:96-103`, `crates/dlabs-plugin-host/src/capabilities/keyvault.rs:27-31`.
- **Change:**
  - Add `KeyVaultError::Throttled { seconds: i64 }` with `#[error("Too many failed attempts; try again in {seconds} seconds.")]`. Return it from `unlock()` in place of `KeyVaultError::Vault(...)`, which today prefixes the message with `Vault error: `.
  - `rewrap()` inherits the variant through `unlock()?`.
  - Guest capability:
    - `DecryptionFailed` and `PublicKeyMismatch` → `Ok(None)` (upstream treats both as `EnvelopeDecryptionException`; Rust today errors on `PublicKeyMismatch`).
    - `Throttled` → `Err` with the exact message above, so DMarket's `internal` 500 carries the readable text. Upstream's `storeOrder` also lets it escape uncaught.
  - No WIT change. The i18n key `dvault::messages.throttled` already exists (`crates/dlabs-i18n/catalogs/en.json:495`).
  - Docs:
    - `docs/00-reference/60-licensing/11-key-protection.md`: upstream adds only a last line linking `10-planning/50-dmarket-single-store-key-and-pin.md`. That is a DMarket planning doc not in the Rust repo, so skip the link or point it at the DMarket package docs.
- **Tests to port:**
  - `test_backoff_after_5_consecutive_failures` → `crates/dlabs-keyvault/tests/hot_vault_test.rs`: after 5 wrong unlocks at 1001-1005, unlocking at 1006 with the correct passphrase matches `KeyVaultError::Throttled { .. }` and its `to_string()` starts with `Too many failed attempts`.
  - `test_backoff_resets_after_successful_unlock`: 4 failures, then the correct passphrase succeeds.
  - Capability test in `crates/dlabs-plugin-host/tests/`: wrong passphrase → `Ok(None)`; throttled → `Err` with the message.
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-keyvault --test hot_vault_test`, `cargo test -p dlabs-plugin-host`

### S3.5 UnlockSignerDialog keeps the dialog open on rejection; PinInput restores a non-digit keystroke
- **Status:** done. Both hunks are in the Rust tree; the upstream diff reverse-applies (`git apply -R --check /tmp/s35.diff`)
- **Upstream:** ee04d4d, `resources/js/kernel/components/keyvault/UnlockSignerDialog.svelte` and `resources/js/kernel/components/ui/primitives/PinInput.svelte`.
- **Rust target:** the same two paths under `resources/js/kernel/`.
- **Change:**
  - `UnlockSignerDialog.svelte` (apply clean, by content comparison; the only differing hunk is `submit()` plus the prop comment):
    - `onUnlock` contract: `async (passphrase) => void | false`.
    - `submit()`: `if ((await onUnlock(passphrase)) === false) { passphrase = ''; return; }` and only then `close(true)`.
  - `PinInput.svelte` (apply clean; only `onInput` differs): keep `typed`. When non-digits were typed (`!raw && typed`), set `event.target.value = digits[index]` and return. Otherwise a masked non-digit character stays in the box.
  - No new i18n keys. Returning `false` from DMarket's `onUnlock` (`plugins/DMarket/frontend/App.svelte:75`) on a 422 is DMarket work.
- **Tests to port:** none upstream. Do a manual browser check: in the DMarket buyer unlock, a wrong passphrase keeps the dialog open with an empty field; typing `a` into the lock-screen PinInput leaves the box empty.
- **Depends on:** -
- **Verify:** `git -C ../core-ori/core diff 684a272 57d0e9d -- resources/js/kernel/components/keyvault/UnlockSignerDialog.svelte resources/js/kernel/components/ui/primitives/PinInput.svelte > /tmp/s35.diff && git apply --check /tmp/s35.diff`, then `pnpm build`

### S3.6 Free license offers go submitted → approved; counterparty sender gate
- **Status:** done (core side). `OrderStateMachine::allows` adds `Submitted -> Approved` for the license vertical only, `OrderRecords::sent_by_counterparty` compares in constant time, and DMarket's mirror `transition_allowed` matches. Wiring the free-offer flow into `LicenseOrderInbox`/`OrderService` stays with S4.6/S4.7
- **Upstream:** ee04d4d.
  - `app/Commerce/Order/OrderStateMachine.php:17-22`: the `license` vertical adds `submitted => approved`, because a free offer skips accept and payment. The signed price of 0 is checked by the callers.
  - `app/Commerce/Order/OrderRecords.php:37-41`: `sentByCounterparty($record, ?$sender)`, where `null` (an in-process caller) passes and otherwise the sender must be non-empty and `hash_equals(counterpartyOf(record), sender)`.
  - `tests/Unit/Commerce/OrderStateMachineTest.php:23,84-96`.
- **Rust target:** `crates/dlabs-commerce/src/order/state_machine.rs:39-44`, `crates/dlabs-commerce/src/order/records.rs:62-99`, `crates/dlabs-commerce/tests/order_state_machine_test.rs`, and the DMarket mirror at `plugins/DMarket/src/order.rs:58-73` (`transition_allowed`, used by the live package; `dlabs-commerce` has no consumer in the workspace).
- **Change:**
  - In the `License` arm, add `OrderStatus::Submitted => matches!(to, OrderStatus::Approved)`. Do the same in DMarket: `(SUBMITTED, APPROVED)` in the non-marketplace branch.
  - Add `OrderRecords::sent_by_counterparty(record, sender: Option<&str>) -> bool`, using a constant-time comparison (`subtle::ConstantTimeEq` or the crate's existing helper).
  - Wiring DMarket's free-offer flow and its sender gate (`LicenseOrderInbox`, `OrderService` lines 250/259/280 upstream) belongs to the DMarket tasks.
  - Docs: `docs/00-reference/60-licensing/50-end-to-end-flow.md:10` gets the line `        (free offer, amount_minor = 0: OrderRequest -> OrderApproved)` (the only difference from upstream in that file).
- **Tests to port:**
  - In `order_state_machine_test.rs`:
    - Move `(Submitted, Approved)` from `test_illegal_transitions_license` (line 32) to the legal list.
    - Add the marketplace cases: `submitted→approved` false, `approved→delivered` false, and an `assert_allows(PaymentReported, Approved)` error whose message contains `marketplace`.
  - New `sent_by_counterparty` cases in `order_store_and_routes_test.rs`: `None` → true; `""` → false; mismatch → false; match → true; a row with only `request_json` (fallback) → true.
  - Mirror the transition case in DMarket's native tests.
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-commerce`, `cargo test --manifest-path plugins/DMarket/Cargo.toml`

### S3.7 Release workflow parity and harness doc
- **Status:** n/a
- **Done:** the Gitea workflows were removed; desktop installers come only from `.github/workflows/release.yml` (see `docs/00-reference/75-native-release.md#publishing`), so there is no `build-bundle.yml` to keep in parity.
- **Upstream:** 16605a9, bbeb402, a6e246d, 855baae, 3025478, plus `app/Support/CoreBundle.php` and `.gitea/workflows/build-bundle.yml`.
- **Rust target:** `.gitea/workflows/build-bundle.yml`, `docs/00-reference/75-native-release.md`, `docs/00-reference/70-docker-test-harness.md`.
- **Change:**
  - **n/a:**
    - `CoreBundle.php` (the `app-queue` `restart: always` unit, cache-daemon `rename()` on one filesystem, `/work` volume).
    - The bundler image and `composer install --no-scripts`.
    - `.deploy/periksa-artefak.sh`, which checks PHP bundle contents.
    - The Rust doc at line 39 still claims that check runs; it does not. Fix the doc or write a Rust checker; do not call the PHP script.
  - **Port to the Rust workflow** (manual merge):
    - Get the release id with `jq -r '.id // empty'`, not `sed`. The release JSON is one line, so a greedy match picks the last `id`; the Rust workflow has this same bug.
    - Token order: `AUTH="token ${RUN_TOKEN:-$TOKEN}"` (job token first).
    - `prerelease: true` when the tag contains `-`; check creation errors with the response body.
    - Upload with `curl -sS --fail-with-body --http1.1 --retry 3 --retry-all-errors`.
    - Add the `Publish to os.dlabs.id/unduh` step (only plain `vX.Y.Z` tags; `PUBLISH_SSH_KEY` / `PUBLISH_KNOWN_HOSTS`; `put $TAG <file> <sha256>` then `finish $TAG`; then curl `…/unduh/$TAG/SHA256SUMS`). Confirm with the owner first that Rust artifacts go to the same receiver.
    - Drop `|| true` on `cargo xtask release --unsigned`, so an artifact that cannot be built fails CI.
  - **Docs:**
    - `75-native-release.md`: add upstream lines 34-35 (public download page, pre-release tags stay private) rewritten for the Rust artifacts.
    - `70-docker-test-harness.md`, under "Limit": add the two upstream bullets (mDNS between containers on one Docker Desktop bridge works, so `/lan/neighbors` lists each other; the mixed local + VPS topology is the DMarket E2E harness). The linked `plugins/DMarket/docs/90-e2e-harness.md` does not exist in the Rust repo: drop the link or point it at `plugins/DMarket/harness/`.
- **Tests to port:** none. Run `actionlint` on the workflow if it is available.
- **Depends on:** -
- **Verify:** `actionlint .gitea/workflows/build-bundle.yml`; a dry run on a `v0.0.0-test` tag (stays private, no publish)

### S3.8 OS notification bridge, ringtone and DChat call/message notifications (upstream `notifyd`)
- **Status:** done. `os_notify.rs` (notify-rust + ringtone + presence lease), the four SDK routes, `resolved_title`/`resolved_body` and the `feed` fields, the `notify` guest hostcalls (`notifications.send`), signal-frame delivery to packages that declare `p2p.signal`, and the DChat message/call notifications are in place. Behavior: [`45-notifications.md`](../../../00-reference/50-workspace/45-notifications.md#os-delivery).
- **Remaining:** clicking a macOS banner opens the intent only when `terminal-notifier` is installed (the legacy API has no click callback); Linux banner placement is the desktop environment's choice.
- **Upstream:** 8d2bd7b. A Go daemon `daemons/notify` (`notifyd`, port 3039, supervised by drunnerd) polls the Laravel notification feed, shows OS notifications through per-OS drivers (`driver_{darwin,linux,windows}.go`), and loops a ringtone for `kind: "call"` until stopped. Laravel side:
  - `OsBridge` (`status`, `nudge`, `sendDirect`, `stopRingtone`); `Notifier::broadcast` nudges the daemon.
  - `NotificationController`: `POST /notifications/presence` (`focused`, cached 35 s), `GET /notifications/os-status`, `POST /notifications/os-send` (title, body, subtitle, click_url, tag, sound, is_call), `POST /notifications/ringtone-stop`; `feed` adds `browser_focused` and `prefs`.
  - `NotificationRecord::toPayload` adds `resolved_title`/`resolved_body` (translated key with params, fallback to the raw text).
  - `sdk_version` `1.1.0` → `1.2.0`; the SDK gains `notify.stopRingtone()`.
  - Frontend: `notify/host.js` reports focus presence every 15 s, hands transient notifications to `os-send` while the daemon runs, and falls back to `Notification` otherwise; `desktop/main.js` opens `?intent=<json>` after the plugin registry is ready (the click URL of a daemon notification).
  - DChat: `CallSignalNotifyListener` raises a high-priority `call` notification on an incoming `offer` when no tab is focused and stops the ringtone on `answer`/`reject`/`hangup`; the mailbox and group fold listeners raise a `message` notification. DChat `App.svelte` and `notify/calls.js` stop the ringtone when the call is picked up in the page.
  - Windows launcher starts the daemon.
- **Rust target:** no Go and no separate daemon.
  - `crates/dlabs-http/src/sdk/notify.rs` and `sdk/mod.rs`: the four routes, the `feed` fields, `resolved_title`/`resolved_body` through `crates/dlabs-i18n`.
  - An `OsNotifier` trait owned by core (`crates/dlabs-core` or `dlabs-http` state) with `status`, `send`, `stop_ringtone`, and one implementation shared by `dlabs-os` and `dlabs-server`. `Notifier` calls it where upstream calls `nudge()`.
  - **Decision: banners go through `notify-rust`.** It is already in `Cargo.lock` (4.19, via `tauri-plugin-notification`) and shows the native banner of each OS. macOS: Notification Center banner at the top right through `mac-notification-sys`; call `notify_rust::set_application("id.dlabs.os")` once so it carries the DLabsOS name and icon. That works only for an installed bundle; an unbundled binary falls back to the Finder identity. Windows: a toast in the bottom-right Action Center; pass the installer's AppUserModelID as `app_id`, otherwise the toast is attributed to PowerShell. Linux: the freedesktop D-Bus notification service; the desktop environment decides where it appears. Rejected: shelling out to `osascript`/`terminal-notifier`/`notify-send`/PowerShell per OS like upstream `notifyd` (three drivers to maintain, `osascript` banners show as Script Editor).
  - **Ringtone:** `notify-rust` plays a one-shot sound only, so port upstream `platform/sound.go`: write `chime.wav` and `ringtone.wav` into the runtime dir once, play the chime once, and loop the ringtone with `afplay` (macOS), `paplay` or `aplay` (Linux), or PowerShell `System.Media.SoundPlayer.PlayLooping()` (Windows) until `stop_ringtone` kills the process. No audio crate.
  - `crates/dlabs-plugin-host`: a guest host call to raise and resolve notifications (gated by `notifications.manage` or a new capability; decide and mirror it in `capabilities.js`), and delivery of `signal` frames to the owning package next to mailbox/feed in `dispatch.rs`, so DChat can see an incoming `offer` without a page.
  - `plugins/DChat/src/{fold.rs,groups.rs}` (message notifications) and a new call-signal handler; `SDK_VERSION` `1.2.0` in `crates/dlabs-plugin-host/src/sdk.rs` and `resources/js/kernel/sdk/capabilities.js`.
- **Change:**
  - apply clean: `resources/js/kernel/notify/host.js`, `desktop/main.js`, `sdk/capabilities.js`, `sdk/members.js`, DChat `frontend/App.svelte`, `frontend/notify/calls.js`, DNotify `Settings.svelte` and `lang/{en,id}.json`, `docs/00-reference/30-runtime-paths.md`.
  - manual merge: `docs/00-reference/{00-architecture,40-feature-map}.md`, `50-workspace/{05-sdk,45-notifications}.md`. Replace `notifyd`/port 3039/drunnerd with the in-process notifier.
  - n/a: `daemons/notify/**`, `launcher/windows/**`, `config/workspace.php` (the SDK version lives in the two Rust/JS constants).
  - In the desktop app `os-status` reports `daemon_running: true` so `host.js` routes through `os-send` and the ringtone works with the window hidden.
- **Tests to port:** `tests/Feature/Sdk/NotificationApiTest.php` (presence, os-status shape with the notifier down, os-send validation) as `crates/dlabs-http` tests; `daemons/notify/decide_test.go::TestShouldShowOS` (OS pref on, skipped while a tab is focused, DND blocks normal but lets high priority through, DND schedule across midnight, per-package OS off) as unit tests of the Rust `should_show_os`/`should_play_sound` pair; the SDK version mirror test.
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-http`, `cargo test -p dlabs-plugin-host`, `pnpm test:js`, `cargo build -p dlabs-os`. Manual on the installed app (not the dev binary, see the bundle identity above): hide the desktop window, call it from another node; a DLabsOS banner appears at the top right with a ringtone that stops when the call is answered or rejected.

### S3.9 P2P contact Dust GC: auto-delete long-dead contacts and propagate the delete
- **Status:** done. `crates/dlabs-p2p/src/{contacts,liveness,local_names,tasks}.rs` carry the upstream patch unchanged (path rewrite only); behavior and env knobs are in [`21-liveness-ghost-pruning.md`](../../../00-reference/50-workspace/70-p2p/21-liveness-ghost-pruning.md#dust-gc-permanent-delete).
- **Upstream:** 6f04043, on `daemons/p2p/src/{contacts,liveness,local_names,tasks}.rs`. `ContactStore::remove_many` (skips self, returns the removed ids); `gc_dead_contacts` in the 60 s maintenance tick removes at most `MAX_GC_PER_TICK = 20` dead contacts, oldest first, exempting self, online peers, LAN neighbors, pinned contacts and contacts with a `local_name`. Trusted contacts are not exempt. The Automerge delete tombstones spread through contact sync, so a removed contact does not come back from a peer.
- **Rust target:** the same four files under `crates/dlabs-p2p/src/`.
- **Change:** apply clean. `crates/dlabs-p2p` is a port of `daemons/p2p`, so the upstream diff applies after rewriting the path: `git -C ../core-ori/core diff fb19def 6f04043 -- daemons/p2p/src | sed 's#daemons/p2p/src/#crates/dlabs-p2p/src/#g' | git apply`.
- **Tests to port:** the upstream tests in the same diff, including `auto_delete_propagates_to_peer_via_sync` (A deletes, B and C receive the tombstone, no resurrection).
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-p2p`.

### S3.10 README quick start runs `env:init` for the Reverb keys
- **Status:** n/a
- **Done:** the Rust core generates the realtime app id, key and secret on first run (`crates/dlabs-config/src/config.rs`, "Fills secrets a fresh install lacks (what `env:init` did)"), so no quick-start step is missing.
- **Upstream:** 7cade9c (`README.md`, `php artisan env:init --port=8000`).

## Notes
- **Commit attribution:** behavior was read from the `../core-ori/core` working tree at `57d0e9d`. Which hunks each listed sha touched is [INFERENCE] where files changed across several commits (for example `boundary-allowlist.php` and `30-runtime-paths.md`); confirm with `git -C ../core-ori/core log --oneline 684a272..57d0e9d -- <file>`.
- **S3.1 folder naming:** Rust names folders from the human-readable `name` (e.g. slug `zz-probe` → folder `Probe`, `installer_test.rs:571`). Porting upstream `assertSafeFolderName` (folder must equal the slug with `-`/`_` removed) would reject those fixtures. Leave it out unless the naming is decided; the slug-ownership check in S3.1 is the essential guard.
- **`p2p reload` is fake:** `apps/server/src/p2p_cli.rs:48-62` only prints, and `update_cli.rs:243` and the U1.1 "done" note rely on it. Flag U1.1 as partly faked until S3.3 lands.
- **PluginChanged ordering:** it is published inside `PackageInstaller::install` today, before the HTTP handler loads the backend. MCP refreshes lazily (`crates/dlabs-http/src/mcp.rs:79+`), so only listeners added later see the wrong order. S3.2 changes this; do it in one cutover with every caller.
- **Unowned frames pile up:** with S3.2, frames for apps no package owns are no longer acked. They stay until mailbox compaction (`POST /api/p2p/mailbox/compact`) expires them. That is intended: it is what upstream's reload-on-install avoids.
- **HOME passthrough (fb61d72) is n/a:** upstream adds `HOME`/`USERPROFILE` to `ServeCommand::$passthroughVariables` because `artisan serve` strips the env. No Rust spawn path calls `env_clear`. The supervisor (`crates/dlabs-supervisor/src/process.rs:36`, `watcher.rs:201`) and the guest `process_run` (`crates/dlabs-plugin-host/src/capabilities/process.rs:203-213`) inherit the env; `claude_cli.rs:534-543` already injects `USER`/`HOME` or `USERNAME`/`USERPROFILE`.
- **`boundary-allowlist.php` is n/a:** the Rust repo has no `PackageBoundaryRatchetTest`. The current upstream allowlist lists `UnlockSignerDialog.svelte` as a kernel import for DMarket, DMarketCatalog, DMarketGoods and DMarketOrderApproval; `plugins/DMarket/frontend/App.svelte:8` already imports it. Port the ratchet test only as its own decision.
- **Upstream `35-process-runner.md`:** the change (bundled `app-queue` uses `restart: always` because `queue:restart` exits 0) is n/a. Rust has no queue worker process; jobs run in-process in `dlabs-jobs`.
- **DMarket `harness/e2e.sh`:** the bc3a9c1 change (`supervisorctl restart queue || php artisan queue:restart`) is n/a. The Rust repo has only `harness/f3-e2e.sh` and the ceremony dry-run.