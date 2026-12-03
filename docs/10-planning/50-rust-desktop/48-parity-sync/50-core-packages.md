# R5: kernel UI and packages built into core (K, CH, MK, CA, W)

Upstream: `../core-ori/core` `main` (`6930ad55`), range `6328ae0..6930ad55`. List a package's commits with `git -C ../core-ori/core log --no-merges --oneline 6328ae0..6930ad55 -- <path>`. Commits that only move settings into the upstream settings store (`012bc328`, `c6cbe86e`, `27bd593f`, `25384484`, `2ad4c838`, `b1e193cc`, `3b0b51c6`, `48e64c0c`, `1fd2ce89`, `70b5a76c`, `1ba05d70`, `f8e737ff`, `730d3d2e`, `17ba7e1f`, `633210ab`, `a9ca8c99`, `f183a2d5`, `1bb09c5f`) belong to the foundation ([60](60-dsystem-foundation.md)); here only their user-visible effect counts (a setting a package reads must exist in the Rust package settings with the same key).

Frontend recipe per file: `git -C ../core-ori/core diff 6328ae0 6930ad55 -- <file> > /tmp/p.diff && git apply --check /tmp/p.diff && git apply /tmp/p.diff`; a failing check is a manual merge that keeps the Rust-only code (runtime widget loading in `Desktop.svelte`, the Tauri shims, `public/build` paths). Kernel catalogs: `resources/js/kernel/lang/{en,id}.json`; server catalogs: `crates/dlabs-i18n/catalogs/{en,id}.json`. Verify kernel work with `pnpm build`, `pnpm test:js`, and screenshots in the dev app.

## Kernel desktop UI

### K1 Dock running indicator, macOS-style full-screen zoom, transform-only window motion
- **Status:** done
- **Upstream:** `70a54108` (`desktop/{Desktop,DockIcon}.svelte`, `windowFocus.js` + test, catalogs), `26a5d0a9` (`desktop/{Background,Desktop,Window}.svelte`, new `windowMotion.js`, `windowStore.js`).
- **Verify:** parity clean for `DockIcon.svelte`, `Window.svelte`, `windowMotion.js`, `windowFocus.js`; `node --test resources/js/kernel/desktop/__tests__/windowFocus.test.js`; screenshot: open apps show a dot under their dock icon; full-screen zoom keeps the wallpaper still.

### K2 Extend mode: each browser tab its own desktop
- **Status:** done
- **Upstream:** `ff491897`: `app/Support/DisplayRegistry.php`, `app/Http/Controllers/Workspace/{DisplayController,DesktopPreferencesController,WindowLayoutController}.php`, `app/Support/WindowLayout.php`; `resources/js/kernel/desktop/{displayModeStore,windowStore}.js`, `plugins/DSystem/frontend/App.svelte`, catalogs, `docs/00-reference/50-workspace/00-desktop-kernel.md`.
- **Rust target:** `crates/dlabs-http` workspace handlers (display registry per tab id, window layout keyed by display), kernel files above.
- **Tests to port:** the display and window-layout feature tests touched by `ff491897`.
- **Verify:** `cargo test -p dlabs-http` (new display test); two browser tabs in extend mode keep separate window sets after reload.

### K3 Liquid Glass strength and blur settings; local background upload
- **Status:** done
- **Upstream:** `ba3e7dc4` (`glassStore.js`, `BackgroundPickerDialog.svelte`, `Desktop.svelte`, `app.css`, `DesktopPreferencesController`, `DesktopGetPreferencesTool`, `routes/desktop.php`), `aaf65ce9` (`BackgroundPickerDialog.svelte`, `backgroundStore.js`, upload route with server size limit and browser-side compression).
- **Rust target:** desktop preferences handlers and MCP tool in `crates/dlabs-http` (`desktop.get_preferences` gains the glass keys), background upload route storing under the data root, kernel files above.
- **Depends on:** S1.15 (done).
- **Verify:** parity clean for `glassStore.js`, `backgroundStore.js`, `BackgroundPickerDialog.svelte`; route test for the upload limit; screenshot of a lower-transparency dock and an uploaded wallpaper.

### K4 Themed Combobox with search; checkboxes stay ticked
- **Status:** done
- **Upstream:** `d56848d7` (`ui/primitives/Combobox.svelte`, catalogs, `31-ui-components.md`), `e677e64f` (`ui/primitives/Checkbox.svelte`, `app.css`).
- **Verify:** parity clean for both primitives; `pnpm test:js`; DP7 depends on this.

### K5 i18n: remaining hardcoded strings, reviewed catalogs, catalogs reload on locale switch
- **Status:** done
- **Upstream:** `70636e9c` (DChat, DMarket, DSystem, widgets and kernel strings into catalogs), `a7a6428e` (catalog review in every package), `a684b676` (`kernel/lib/i18n/{catalogs,index}.js` + test: reload package catalogs, bust the server locale cache, sync `<html lang>`), `lang/id/validation.php` (Indonesian validation messages, `e89a9e0d`).
- **Rust target:** each package's `frontend/lang/*.json`, `resources/js/kernel/lang/*.json`, `resources/js/kernel/lib/i18n/*`; validation messages in `crates/dlabs-i18n/catalogs/id.json` under the keys the Rust validators use; the locale endpoint drops its cache on switch.
- **Verify:** `node --test resources/js/kernel/lib/__tests__/i18n.test.js`; `pnpm parity --all` shows no catalog difference outside allowlisted Rust-only keys; switching to Indonesian relabels an open DChat window without reload.

### K6 P2P client: one failing listener does not stop the others
- **Status:** todo
- **Upstream:** `64acd534`: `resources/js/kernel/p2p/client.js`.
- **Verify:** apply clean; `pnpm test:js`.

### K7 Window layout save survives a failed broadcast
- **Status:** todo
- **Upstream:** `b387d805`: `WindowLayoutController`, `WindowLayout`, `tests/Feature/Workspace/WindowLayoutBroadcastTest.php`.
- **Rust target:** the window-layout handler in `crates/dlabs-http` and its realtime broadcast (`crates/dlabs-realtime`).
- **Verify:** port the test; `cargo test -p dlabs-http`.

### K8 Frontend dependencies: Yjs, Tiptap collaboration, bundled JetBrains Mono
- **Status:** done
- **Upstream:** `b201c373`, `d1ed5589` (`package.json` Yjs, `y-protocols`, Tiptap collaboration extensions pinned to the locked Tiptap version), `ff6dc53e` (`@fontsource/jetbrains-mono`, `vite.config.js`, no font CDN).
- **Rust target:** `package.json`, `pnpm-lock.yaml` (pnpm here, not npm), `vite.config.js`.
- **Verify:** `pnpm install`, `pnpm build` (no network font request in the built CSS), `pnpm test:js`.

### K9 System-settings package lookup by role instead of slug
- **Status:** todo
- **Upstream:** `ebd306e6`, `84c72d1c`, `aa9a40ec` (`da2f7d28` PR #17): `Desktop.svelte`, `Launchpad.svelte`, `lib/systemOperation.js` + `__tests__/systemOperation.test.js`, `DockOrder`, `PluginManager`, `tests/Feature/Packages/SystemSettingsRoleTest.php`, `plugins/DSystem/Tests/Feature/InspectPackageTest.php`.
- **Rust target:** `crates/dlabs-http` (`DockOrder` pinned slugs, `PluginManager` trusted `protected` flag for in-tree vs external packages, picking lowest-slug protected `role: "system-settings"` package), kernel files above.
- **Tests to port:** `SystemSettingsRoleTest.php`, `DockOrderControllerTest.php` hunks, `systemOperation.test.js` lowest-slug case.
- **Verify:** `cargo test -p dlabs-http`; `node --test resources/js/kernel/lib/__tests__/systemOperation.test.js`; `pnpm build`.

### K10 Kernel convergence
- **Status:** todo
- **Depends on:** K1-K9, SY tasks that D-R1 approves.
- **Change:** walk every remaining `resources/js` and `resources/css` difference from `pnpm parity --package kernel`; apply or allowlist with the Rust reason (runtime widget loader, Tauri notification shim, `externalPackages.mjs` which is a Laravel/Vite build step the Rust runtime loader replaces).
- **Verify:** `pnpm parity --package kernel` exits 0; `pnpm build`; `pnpm test:js`.

## DChat

`git -C ../core-ori/core log --no-merges --oneline 6328ae0..5489788d -- plugins/DChat` lists 32 commits; 57 files differ, 67 exist only upstream (new components `FilePreviewDialog`, `MeetingBanner`, `MeetingPanel`, `MeetingStage`, `SidePanel`, many `lib/*` with tests). Backend: Rust guest `plugins/DChat/src`; routes at parity except `PUT /mutes`. Calls ride the core P2P signal path (`p2p.inbound` `signal`, S3.8).

### CH1 Messaging UI: quote jump, copy, links, multi-file send, sidebar sections, unread divider, formatting, side panel, multi-forward, group tools, contact map
- **Status:** todo
- **Upstream:** `72f4110b`, `bfacb173`, `e07c1ed5`, `4ac4ae19`, `c56081b0`, `87f8699c`, `bb06fe92`.
- **Change:** copy the frontend files and `lib/*` with tests; add any guest route they call.
- **Verify:** parity clean for the files; `node --test plugins/DChat/frontend/lib/__tests__/*.test.js`.

### CH2 Files: batch preview, document preview before sending, upload bubbles
- **Status:** todo
- **Upstream:** `4ffe6137` (file preview), `c237777c`, `03516ef5`, `10d00c58`; `components/FilePreviewDialog.svelte`.
- **Verify:** parity clean; send a PDF and three images in one batch between two nodes.

### CH3 Calls: comfortable calls, call records, swap/drag/mirrored self-view, screen share with sound, voice to video, reconnect, busy reply, OS ringtone stop
- **Status:** todo
- **Upstream:** `4ffe6137`, `578d3546`, `b57fd60a`, `b5493f3a`, `c6803e9e`, `b2d4dd25`.
- **Rust target:** frontend; call-record rows in the guest; ringtone stop through the S3.8 notification/sound path.
- **Verify:** parity clean; a two-node call: switch voice to video, share screen with audio, hang up stops the ringtone on the callee.

### CH4 TURN relay for calls behind symmetric NAT
- **Status:** todo
- **Upstream:** `d646ac64` (`feat(p2p)`: Cloudflare Realtime TURN credentials), `7d89bc34` (config keys).
- **Rust target:** `crates/dlabs-p2p` or `crates/dlabs-http` credential endpoint returning short-lived TURN credentials from the Cloudflare keys in settings; no keys → the endpoint answers `unavailable` and calls fall back to STUN, as upstream does.
- **Verify:** unit test of the credential request signing; endpoint test without keys answers `unavailable`.

### CH5 Group meetings
- **Status:** todo
- **Depends on:** D-R2.
- **Upstream:** `c2aab209` (Cloudflare Realtime SFU), `00df9d5e` (direct mesh), `24e0b6a0` (video only for the last two speakers in large meetings), docs `06245518`, `31d1319b`, `a11b1b84`, `efb9d11f`, `e9c69f3f`, `components/Meeting*.svelte`, `lib/{meeting,meetingLayout,mesh,peerLayout}.js` + tests.
- **Verify:** parity clean for the files; JS tests; a three-node mesh meeting.

### CH6 Cards into groups, notification mutes, mute list in settings, convergence
- **Status:** todo
- **Upstream:** `a109d3c5` (share cards into groups), `7e7f211c` (server notifications honor mutes and name groups), `b1e193cc` (mute list in package settings, route `PUT /mutes`).
- **Change:** port the route and the mute check in the guest's notification path; then copy every remaining differing DChat frontend file and the package docs (`10-messaging.md` .. `50-groups.md`, `README.md`).
- **Verify:** `pnpm parity --package DChat` exits 0; DChat Rust and JS tests.

## DMarket and DCalendar

### MK1 DMarket strings, catalogs and remaining frontend
- **Status:** todo
- **Upstream:** `70636e9c`, `a7a6428e` (strings and catalogs in `developer/SubmitAppPage.svelte`, `org/OrgWorkspace.svelte`, `reseller/*`), settings keys from `012bc328`.
- **Verify:** parity clean for the DMarket frontend files those commits touch.

### MK2 DMarket S4.11.H and route parity
- **Status:** todo
- **Upstream:** S4.11 phase H in [46-upstream-sync/40-dmarket](../46-upstream-sync/40-dmarket.md) (package consolidation and docs), the SRS `docs/srs/dmarket-reseller/**` that exists only upstream.
- **Change:** finish S4.11.H; then check the route report: upstream routes reported missing (`/orders/{order}/{accept,approve,reject,expire}`, `/orders/{order}/proof`, `/payment-qris`, `/products`, `/releases`, `/signers`, `/signer/verify`, `/certs`, `/keys`, `/offers`) may exist under a different Rust module or prefix; for each, either point to the Rust handler (fix the parity script if it misread) or port it.
- **Verify:** `pnpm parity --package DMarket` exits 0 for routes; DMarket tests.

### CA1 DCalendar catalogs and settings keys
- **Status:** todo
- **Upstream:** `a7a6428e` (`frontend/lang/id.json`, `lang/id/errors.php`), `012bc328` (legacy keys to package settings).
- **Verify:** parity clean for DCalendar.

## Widgets

### W1 AiChat: resume a session whose first turn left a transcript; strings
- **Status:** todo
- **Upstream:** `181da2e5` (`fix(ai-chat)`), `70636e9c`, `a7a6428e`, `README.md`, `docs/20261124-conversational-contact-replies.md`; settings moves (`27bd593f`, `25384484`, `2ad4c838`) only as key names.
- **Rust target:** `widgets/AiChat/src` session start path, `widgets/AiChat/frontend`.
- **Verify:** port the session-resume test; parity clean for AiChat frontend.

### W2 AI Usage rail widget
- **Status:** todo
- **Depends on:** R1.2, D-R3.
- **Upstream:** `bdc34d32`: `widgets/AiUsage/**` (frontend `Usage.svelte`, `ProviderSection.svelte`, `ProviderPicker.svelte`, `lib/usage.js` + test, manifest, catalogs).
- **Rust target:** new `widgets/AiUsage/` (frontend copied whole, manifest with the Rust runtime keys), backend route from R1.2.
- **Verify:** `node scripts/build-package-frontend.mjs widgets/AiUsage`; JS test; the rail shows plan-limit bars for the providers installed on this machine (Antigravity at least).

### W3 Battery rail widget
- **Status:** todo
- **Depends on:** R1.2.
- **Upstream:** `af6832c4`: `widgets/Battery/**` (frontend `Battery.svelte`, `BatteryGlyph.svelte`, `lib/battery.js` + test, manifest, catalogs).
- **Verify:** build and JS test; on this MacBook the rail shows charge, charging power, time estimate and health.

### W4 Metrics matches the OS monitors; rolling CPU average
- **Status:** todo
- **Upstream:** `10bbb6b0` (disk, RAM, CPU computed as Finder/Activity Monitor, `free`/`df`, Task Manager do), `e317b07e` (rolling CPU average + tests), Go files `widgets/Metrics/daemon/metrics/{diskfree_*,ramused_*}.go`; frontend `OverviewWidget.svelte`, `SystemMonitorApp.svelte`, `metricsFormat.js`.
- **Rust target:** `crates/dlabs-metrics` (port the per-OS formulas from the Go files), frontend files.
- **Verify:** `cargo test -p dlabs-metrics`; `node --test resources/js/__tests__/metrics-format.test.js`; numbers within 1% of Activity Monitor on this Mac.

### W5 Greeting and remaining widget convergence
- **Status:** todo
- **Upstream:** Greeting `frontend/lang/id.json`, `manifest.json`; every remaining widget difference.
- **Verify:** `pnpm parity --package widgets` exits 0.
