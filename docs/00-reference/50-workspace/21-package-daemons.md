# Package Daemons (manifest `daemon` / `daemons`)

> [!NOTE]
> **Phase 6 Update (P6.3):**
> Package Go daemons (`metricsd` in Metrics, `termd` in DCode) and Python agent workers (`dcode-agent`, `aichatd`) have been removed from package manifests and disk. All terminal sessions, metrics collection, and agent runtimes are handled by native Rust crates. Only standard WASM guests and supervised sidecars (e.g. `code-server`) remain supported.

How widgets, plugins, and core declare persistent daemons and what `daemon:sync` does. Runner (`drunnerd`, `daemons/drunner/`) unit contract: [`../35-process-runner.md`](../35-process-runner.md).

## Ownership & locations

`DaemonManager::discover()` scans `widgets/*/manifest.json`, `plugins/*/manifest.json`, and `daemons/*/manifest.json` (core daemons without a package, e.g. `p2pd`: `daemons/p2p/manifest.json`, `kind:"core"`, always on, not uninstallable). The `"daemon"` block is identical in all three. Runtimes: `go`, `python`, `rust`.

| What | Where | Git |
|---|---|---|
| Source | `{package}/daemon/{daemonSlug}/` (core: the manifest's folder) | tracked, ships with `*:pack` |
| Build & runtime artifacts (binary, `.venv`, socket, sqlite) | `storage/daemons/{daemonSlug}/` | ignored |
| Logs | `storage/logs/drunner/{slug}[-error].log` | ignored |

Without a runner (fresh install, CI), `DaemonManager::renderPlist()` writes `com.dlabs.server-test.daemon.{slug}` to `~/Library/LaunchAgents/`; token substitution must stay equivalent in both readers (`daemons/drunner/fixture/setara-plist-proof.sh`).

Docker test image: `DaemonManager` is macOS/`launchctl` only and `drunnerd` is absent, so daemons run as Supervisor programs outside `daemon:sync` (`p2pd`, `p2plisten`, `metricsd`, `aichatd`, `termd`, `dcode-agent`; `.deploy/docker/supervisord.conf`). `gopsutil` there reports container metrics. `ai-chat` is omitted from that image.

## `daemon` block

```jsonc
"daemon": {
  "name": "metricsd",
  "runtime": "go",
  "build": ["go build -ldflags=\"-s -w\" -o {RUNTIME}/metricsd ."],   // cwd {SOURCE}, skipped if "ready" exists
  "ready": "{RUNTIME}/metricsd",
  "port": 3030,                    // optional; also {PORT}
  "socket": "{RUNTIME}/x.sock",    // optional; also {SOCKET}
  "program": ["{RUNTIME}/metricsd", "-addr", "127.0.0.1:{PORT}"],
  "health": "http://127.0.0.1:{PORT}/healthz",
  "cwd": "{SOURCE}",               // default
  "env": { "LARAVEL_ROOT": "{ROOT}" }
}
```

Restart/backoff/crashloop/requires policy: [`../35-process-runner.md`](../35-process-runner.md). Tokens (in `build`, `ready`, `program`, `cwd`, `env`, `health`): `{ROOT}`=`base_path()` · `{SOURCE}` · `{RUNTIME}`=`storage/daemons/{daemonSlug}` · `{HOME}` · `{UID}` · `{PORT}` · `{SOCKET}`. Write port/socket once and reuse the tokens. Unknown tokens stay intact. Examples: `widgets/Metrics/manifest.json`, `widgets/AiChat/manifest.json`.

Several daemons per package: add `"daemons": [...]` next to `"daemon"`; each entry needs its own `"name"` (the daemon's slug, used for `daemons/{name}` and `storage/daemons/{name}`), e.g. `plugins/DCode/manifest.json` (`termd` + `dcode-agent`).

## `php artisan daemon:sync`

`daemon:sync {--slug=} {--purge} {--dry-run} {--abaikan-runner}`, idempotent:

1. Scan the three globs.
2. **Build** missing artifacts (`go build` / `python -m venv` + `pip install`), for all slugs including runner-owned; units without `build` are skipped.
3. `POST /reload` to the runner, then `GET /units` for the slugs it owns. Order is binding: asking first would see a new package as free and write a plist the runner then refuses forever.
4. For slugs not owned by the runner: write plist + `launchctl bootstrap`; orphan sweep (`bootout` + delete plist, artifacts with `--purge`).

Runner installed but silent → sync fails instead of guessing; `--abaikan-runner` overrides. `--dry-run` writes nothing. `--slug=` limits to one package.

## Automatic triggers

`widget:install` (sync), `widget:uninstall` (`sync --purge`), `RebuildAssetsJob` step "Sync runner", `bin/install.sh` STEP 9.6 (+ AiChat secret bootstrap).
