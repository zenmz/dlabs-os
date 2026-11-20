# Setting up core on a Windows localhost (2026-11-18/19)

Plan and findings for running `core/` at `http://127.0.0.1:5758` on a non-admin Windows account (dependencies, DB schema, frontend build, daemon binaries; toolchains and caches on D:). Read when bringing up core on Windows.

## Starting state

PHP 8.4, Composer, Node 24, `.env` ready. Needed: `composer install`, `npm install`, backup + `migrate` (8 pending, 3 drop columns), `npm run build`, daemon rebuild (17 newer commits), Go 1.26+ and Rust (not installed), MSVC Build Tools (needs admin; account is not admin).

## Locations on D:

| Content | Location | User-level environment |
|---|---|---|
| Go | `D:\Dev\go` | `GOROOT`, PATH `D:\Dev\go\bin` |
| Go workspace/caches | `D:\Dev\cache\gopath`, `go-mod`, `go-build` | `GOPATH`, `GOMODCACHE`, `GOCACHE` |
| Rust toolchain | `D:\Dev\rust\rustup` | `RUSTUP_HOME` |
| Cargo + package cache | `D:\Dev\rust\cargo` | `CARGO_HOME`, PATH `D:\Dev\rust\cargo\bin` |
| Composer cache | `D:\Dev\cache\composer` | `COMPOSER_CACHE_DIR` |
| npm cache | `D:\Dev\cache\npm` | `npm config set cache` |

Set the variables before running installers, or `rustup` writes to `C:\Users\<user>\.rustup`. MSVC Build Tools still use ~1-3 GB on C: (Windows SDK, package cache) regardless of install location.

## Procedure

**A. Needs admin (parallel with B):** 1. Install Visual Studio Build Tools 2022, workload "Desktop development with C++", installation location on D:.

**B. Toolchains on D:**
2. Create `D:\Dev\...`, set the environment variables.
3. Move Composer and npm caches to D:; delete old C: caches after the new ones are in use.
4. Extract the Go 1.26+ zip to `D:\Dev\go`.
5. Install Rust via `rustup-init` (`stable-x86_64-pc-windows-msvc`).
6. Check `go version`, `rustc --version`, `cargo --version`; nothing may land on C:.
7. Restart VS Code so terminals and Claude Code read the new PATH.

**C. Application:** 8. `composer install`. 9. `npm install`. 10. Copy `database/database.sqlite` to `database/database.sqlite.bak-20261118`. 11. `php artisan migrate`. 12. `npm run build`.

**D. Daemons:** 13. Rebuild the runner (`daemons/drunner`) to `storage/daemons/drunner/drunnerd.exe`. 14. `php artisan daemon:sync` (metrics, DCode, DMigrasi, DNetAdmin, DataTracert, P2P), then reload the runner. P2P (Rust) needs stage A; without it, Go daemons build and P2P follows.

**E. Run and check:** 15. `php artisan serve --port=5758` (Octane is not used on Windows: needs `ext-pcntl`). 16. Dock populated, plugin windows open, console clean. 17. Daemons up, no errors in `storage/daemons/*/err.log`.

## Findings

### Daemon build commands break when the project path contains spaces
`php artisan daemon:sync` failed on the first daemon with `'D:\Joko\Project\Dlabs' is not recognized as an internal or external command`. Manifest build commands use tokens such as `{RUNTIME}`, substituted unquoted (`DaemonManager::tokens()`, and in Go `daemons/drunner/unit/token.go`); the path `D:\Joko\Project\Dlabs Projects\core` is split at the space. Not Windows-specific. Workaround: build manually with the path quoted. The code fix must change PHP and Go together (see [`20261119-daemon-build-path-with-spaces.md`](20261119-daemon-build-path-with-spaces.md)).

### Plugin daemons have no Windows variant
DCode, DMigrasi, DNetAdmin, and DataTracert manifests write build output without `.exe` (e.g. `{RUNTIME}/termd`) and have no `windows` block; the DCode Python daemon uses `.venv/bin/pip`, absent on Windows. Core daemons (Metrics, AI Chat, P2P) already use `{EXE}` or a `windows` block. These four plugin daemons do not build or run on Windows; fix in each plugin repo.

### Plugin repos aligned with `main`
After resetting core to `origin/main`, DWebEnv and DCode were on old work branches (`feat/managed-projects`, `feat/open-folder`) needing dropped core commits, giving `Interface "App\Contracts\ManagedProjects" not found` and HTTP 500 on DCode endpoints. Local changes of DCode, DWebEnv, DMigrasi were stashed (`lokal sebelum ikut main 19-11-2026`), all plugins moved to `main` and pulled, then plugin migrations (3 new, all additive) and a frontend rebuild ran.

### DMigrasi has two paths that cannot exist on Windows
`daemon/dmigrasi/backfill/nul.go` and a file named `:` in `daemon/dmigrasi/skrip/perbaiki-sisa-perkumpulan/`. Both are excluded via sparse-checkout and pulls use `git -c core.protectNTFS=false merge --ff-only`. If `nul.go` is missing from the index, Windows `git status` wrongly shows `D manifest.json`.

### Starting everything
The runner is not an autostart (Task Scheduler ONLOGON needs admin); start manually from `core`:

```powershell
php artisan serve --port=5758
php artisan reverb:start
.\storage\daemons\drunner\drunnerd.exe serve --root "D:\Joko\Project\Dlabs Projects\core" --addr 127.0.0.1:3034
php artisan p2p:listen
php artisan queue:work
```

The runner then starts AI Chat, Metrics, and P2P itself. `p2p:listen` and `queue:work` are NOT started by the runner; on macOS they have launchd plists (`deploy/launchd/`), Windows has no equivalent.

- Without `p2p:listen`, incoming mailbox messages pile up in the daemon inbox: DChat messages are not saved when the DChat window is closed, the AI assistant does not answer contacts, node-to-node task handovers do not arrive (first start found 31 held DChat messages).
- `p2p:listen` reconnect-looped on Windows: the `/events` connection dropped after the first `identity` frame ("Unable to read from stream"). Cause: `read_timeout => 0` in `app/Console/Commands/P2pListen.php`, which Guzzle passes to `stream_set_timeout(..., 0, 0)`; on Windows every `fread` on an idle stream then fails. Changed to 60 seconds (safe: the daemon sends an SSE keep-alive every 15 s); verified stable.
- Two `RebuildAssetsJob` jobs from 2026-09-13 sit in the queue and run once `queue:work` starts; decide to run or drop them first.
- To survive closing the terminal, start in the background with output in `storage/logs/`:

```powershell
$core = "D:\Joko\Project\Dlabs Projects\core"
Start-Process php -ArgumentList '"artisan"','p2p:listen' -WorkingDirectory $core -WindowStyle Hidden -RedirectStandardOutput "$core\storage\logs\p2p-listen.out.log" -RedirectStandardError "$core\storage\logs\p2p-listen.err.log"
```

## Risks

- Migrations drop old sync-data columns, DProject cost columns, and AI columns in `projects`; the step 10 backup is the only way back.
- Without stage A, the P2P daemon keeps the old 2026-09-13 binary.
- `artisan serve` does not die with its shell; kill it via port 5758 before restarting.
