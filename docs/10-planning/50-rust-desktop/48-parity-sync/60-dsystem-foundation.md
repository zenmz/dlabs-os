# R6: DSystem and the system foundation (SY1-SY7)

Upstream built a system foundation in `6328ae0..5489788d` (`git -C ../core-ori/core log --no-merges --oneline 6328ae0..5489788d -- app/Settings app/DataRoot app/SystemOps app/Support daemons/drunner plugins/DSystem`): a SQLite settings store replacing `.env`/config, a DataRoot with an optional encrypted volume, a tier-2 vault with one PIN and a recovery key, a file-backed system-operations queue (update, rebuild, reboot, runner-update, encrypt-data-root, retire-env), safe mode, and a desktop update dialog. DSystem's new panels are its UI. Most of the PHP mechanics (Octane, launchd takeover, `.env` retire, Composer) have no meaning in the single Rust binary, so each task ports the user-facing contract onto what Rust already has (`crates/dlabs-config`, `dlabs-keyvault`, `dlabs-supervisor`, `dlabs-server update`), and answers `unavailable` for the rest. Scope per task follows decision D-R1 in the [README](README.md#decisions-the-owner-must-make).

DSystem frontend today: 7 files differ, 17 exist only upstream (`components/{EnvConfigPanel,SettingsPanel,SystemOperationsPanel,VolumePanel}.svelte`, `lib/{envConfig,labels,operation,reconnect,settingValue,volume,volumeWizard}.js` + tests). Kernel upstream-only: `desktop/{SystemUpdateDialog,RecoveryKeyNotice}.svelte`, `desktop/{desktopBoot,lockSync}.js`, `lib/{safeMode,saveFailure,systemOperation}.js`, `safemode/SafeModeScreen.svelte` + tests. DSystem routes are served by core (`crates/dlabs-http/src/router.rs`, `/api/plugins/dsystem/*`).

### SY1 Appearance: background, light/dark and Liquid Glass in one section
- **Status:** todo
- **Depends on:** K3.
- **Upstream:** `53d36ab5` (`DSystem/frontend/App.svelte` Appearance section; desktop menu opens it; `desktop/ThemeDialog.svelte` removed from the menu path), `eb50e98f` (taller window bar, roomier DSystem spacing, `app.css`), `ba3e7dc4` (glass sliders in Appearance).
- **Verify:** parity clean for the hunks (the whole `App.svelte` converges in SY7); screenshot of DSystem Appearance; the desktop context menu "Change background" opens it.

### SY2 Settings panel over the Rust settings
- **Status:** todo
- **Depends on:** D-R1.
- **Upstream:** `5a17da08` (settings controller: list, set, reset schema keys), `cb7aee1c`, `7fa2343b` (internal and `packages.*` keys read-only), `48e64c0c` (en/id labels for every node setting), `lang/{en,id}/system.php`; DSystem `components/SettingsPanel.svelte`, `lib/{labels,settingValue}.js` + tests.
- **Rust target:** a settings schema registry in `crates/dlabs-config` (key, type, default, flags `internal`/`sensitive`/`secret`, label key), routes at upstream paths in `crates/dlabs-http`, labels in `crates/dlabs-i18n/catalogs`.
- **Change:** list only keys the Rust core and packages really read; sensitive values masked unless revealed, as upstream.
- **Verify:** route tests; JS tests for `labels`/`settingValue`; screenshot of the panel with a changed and reset key.

### SY3 System operations and the update dialog
- **Status:** todo
- **Depends on:** D-R1.
- **Upstream:** queue and envelope `7dea93b2`, `53cef964`, `8be12b63`; handlers `62dd7c6c` (rebuild), `e0173324` (update), `c988f2d8` (reboot); dialog `007a393c`, `64daf099`, `6eb7efcd`, `4a76b415`, `6137cc45`, `def28d2c`, `41790515`, `f7855ece`; kernel `lib/{systemOperation,systemReconnect}.js`, `desktop/SystemUpdateDialog.svelte`; DSystem `components/{SystemOperationsPanel,UpdatePanel}.svelte`, `lib/{operation,reconnect}.js`, `93ade1b0` (helpers move to the kernel, DSystem re-exports).
- **Rust target:** `crates/dlabs-jobs` or `crates/dlabs-supervisor` for a persisted operation record (id, type, state, steps, current step, error), operations `update` and `rebuild` mapped onto the existing `dlabs-server update {check|apply|rebuild}` code paths, `reboot` onto the supervisor restart; `GET/POST /api/system/operations*` and `/api/system/upgrade` at upstream shapes.
- **Change:** runner-update, encrypt-data-root and retire-env answer `unavailable` with a reason unless D-R1 says otherwise.
- **Verify:** route tests for queue, step count monotonic across reconnect, cancel; JS tests; a dev-profile update check shows the dialog and reconnects after restart.

### SY4 Safe mode and save failures
- **Status:** todo
- **Depends on:** D-R1.
- **Upstream:** `ba5ee6e0`, `8b8d601c`, `3a88c4ae`, `ced7786b`, `6a6c3f7e` (safe mode when the data root cannot be resolved; status screen with retry), `eb8291dd`, `50b7731f` (workspace saves fail soft, kernel reports refused saves); kernel `safemode/SafeModeScreen.svelte`, `lib/{safeMode,saveFailure}.js` + tests.
- **Rust target:** `crates/dlabs-core` boot: when the data root or core DB is unavailable, serve only the safe-mode screen and its retry route; workspace save handlers return the upstream refusal shape.
- **Verify:** JS tests; a dev profile with an unreadable data root boots into the safe-mode screen.

### SY5 Lock sync across tabs and the recovery key notice
- **Status:** todo
- **Upstream:** `480316c6`, `60753fe3`, `fbab5089` (tier-2 vault, one 6-digit PIN, recovery key, tab-safe lock sync); kernel `desktop/lockSync.js`, `desktop/RecoveryKeyNotice.svelte`, `LockScreen.svelte`, `LockSettingsDialog.svelte`, tests `lockStore.test.js`, `lockSync.test.js`; routes `routes/desktop.php` vault `unlock` (throttle 8/min) and `lock`.
- **Rust target:** `crates/dlabs-keyvault`, lock routes in `crates/dlabs-http` (`/api/lock/*` exist), kernel files above.
- **Verify:** JS tests; locking in one tab locks the other; the recovery key is shown once after enabling the PIN.

### SY6 Encrypted volume and configuration-file panels
- **Status:** todo
- **Depends on:** D-R1 (default: not ported).
- **Upstream:** `bf60365e`, `b2616104`, `e3bc43d7`, `262d9031`, `739aaec5` (encrypt-data-root with hdiutil/gocryptfs, recovery), `28187572`, `a9a6fb53` (`.env` import/compare/retire); DSystem `components/{VolumePanel,EnvConfigPanel}.svelte`, `lib/{volume,volumeWizard,envConfig}.js` + tests.
- **Change (default):** copy the panels so DSystem is byte-equal, and make their routes answer `unavailable` with a translated reason ("not available in the native build"); the panels already render that state. Port the real backend only if D-R1 says so.
- **Verify:** parity clean for the files; JS tests; the panels show the unavailable state, not a broken one.

### SY7 DSystem convergence
- **Status:** todo
- **Depends on:** SY1-SY6.
- **Change:** copy every remaining differing DSystem file (`App.svelte`, `api.js`, `components/UpdatePanel.svelte`, catalogs, `manifest.json` user-visible keys, `README.md`).
- **Verify:** `pnpm parity --package DSystem` exits 0; `node scripts/build-package-frontend.mjs plugins/DSystem`; `pnpm test:js`.
