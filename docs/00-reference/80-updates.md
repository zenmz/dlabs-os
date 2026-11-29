# Node Updates via git

Git-based self-update: commands, auto switch, skip rules, rebuild, scheduling, UI endpoints, limits.

An install from a clone is a set of git repos: core (with all built-in packages) plus one per non-built-in package ([`10-structure.md`](10-structure.md#repositories-and-untracked-data)). Updating = `git merge --ff-only` in each, then rebuild, run by a scheduled `drunnerd` unit. Repos with local modifications are skipped, so developer work is never overwritten. Status is **R&D**: detected updates apply immediately; no release channel, versions, or rollback.

## Commands

```bash
php artisan update:check                  # report each repo's state, touch nothing
php artisan update:check --only=core
php artisan update:apply                  # pull + rebuild (bypasses the auto switch)
php artisan update:apply --terjadwal      # honors the switch; used by the drunner unit
php artisan update:apply --dry-run        # name what WOULD be pulled
php artisan update:apply --no-rebuild     # pull only
php artisan update:rebuild                # rebuild step only
```

## Auto switch

`App\Support\Updater\UpdatePolicy` stores `updater_auto` in `Setting` (default **on**), read fresh per call (no `octane:reload`). Only **`--terjadwal`** is gated; manual apply (plain `update:apply`, the Apply button) bypasses it, otherwise the button would do nothing silently.

## Per-repo decision

`git fetch --prune`, then:

| State | Action |
|---|---|
| up to date | untouched (still listed in the report) |
| behind, clean, fast-forwardable | `git merge --ff-only` |
| uncommitted changes | **skipped**, reason stated |
| unpushed commits | **skipped**, reason stated |
| diverged history | **skipped** (needs a person) |
| detached HEAD / no upstream | **skipped** |

The guard is `App\Support\PackageRepoGuard`, also used by `plugin:uninstall`; it protects work with no copy elsewhere. On a dev machine (dirty tree) auto-update therefore rarely pulls anything, by design.

## After pulling

If any repo changed, `dlabs-server update rebuild` (`apps/server/src/update_cli.rs::run_rebuild`) runs **once**: rebuild the frontend bundle, migrate the core database, reload the daemon supervisor when one is installed, then ask any running server to rescan its packages (`POST /api/packages/reload`). It runs as a **separate process** because the running server cannot reload code it already executed; for the same reason **core is pulled last**. Package backends and jobs need nothing further: the job worker and the router resolve the guest through the live manager.

## Scheduling

Dropin `daemons/drunner/units.d/core-self-update.json`: `oneshot`, cron `*/15 * * * *`, `overlap: skip` (a cycle includes `npm run build`), timeout 30 min. Not a Laravel scheduler entry: no install runs `schedule:run`. It carries **`"bundle": false`**: artifacts have no `.git`, so `RepoInventory` is empty there ([`75-native-release.md`](75-native-release.md#repo-dropins-selection-per-dropin)). Runner internals: [`35-process-runner.md`](35-process-runner.md).

## On screen

System Center → **Updates** (plugin DSystem panel): switch, per-repo table, check/apply buttons, last result. Logic stays in core (`app/Support/Updater/`).

| Endpoint | Content |
|---|---|
| `GET /api/plugins/dsystem/updates` | repo list + switch + last run; **no git touched** |
| `GET /api/plugins/dsystem/updates/{name}` | one repo's state incl. its `git fetch` |
| `PUT /api/plugins/dsystem/updates/settings` | `{auto: bool}` |
| `POST /api/plugins/dsystem/updates/apply` | pull + rebuild now |

Per-repo requests fire in parallel so rows render before any state is known; one merged request would hold an Octane worker for every `git fetch` (over a minute with ~20 repos).

## Desktop bundle updates (Tauri updater)

Packaged desktop installs (`DLabsOS`) contain no `.git` directory. When `apps/desktop` boots the embedded core server, it attaches `TauriDesktopUpdater` (`dlabs_http::DesktopUpdater`) backed by `tauri-plugin-updater` and the release endpoint/pubkey in `apps/desktop/tauri.conf.json`:

- `GET /api/plugins/dsystem/updates` includes the `"core"` row whenever `.git` OR `DesktopUpdater` is present; headless bundles without either omit `"core"` (and `GET /api/plugins/dsystem/updates/core` reports `"state": "unavailable"`).
- `GET/POST /api/plugins/dsystem/updates/core` delegates to `DesktopUpdater::check()`, translating available versions into `"state": "behind"` (`"v{version} available"`) or `"state": "current"`, and `"state": "skipped"` on feed error.
- `POST /api/plugins/dsystem/updates/apply` runs `DesktopUpdater::check()` -> `apply()` (downloads and installs without restarting synchronously), propagates check/install errors into `"ok": false`, persists `last_run` (`dlabs_core::support::updater::LAST_RUN_KEY`), returns the HTTP response, and triggers `DesktopUpdater::restart()` (`AppHandle::restart()`) asynchronously ~250ms later.

## Limits

- Headless binary bundles without `DesktopUpdater` and without `.git` report `"unavailable"` on `/updates/core` and cannot self-update through git.
- No rollback beyond `git` on clone installs or OS installer replacement on desktop bundles.
- No commit-signature check on git clones; desktop bundle updates are verified by the `minisign` public key in `apps/desktop/tauri.conf.json`.
