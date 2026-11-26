# Process runner: DRunner

> [!NOTE]
> **Rust core runtime (live):**
> The legacy Go process runner daemon (`drunnerd` at `daemons/drunner/`), along with package Go daemons (`termd`, `metricsd`) and Python workers (`aichatd`, `dcode-agent`, `dcode-audit`), has been permanently removed. Process supervision, PTY sessions, system metrics, and agent execution run **in-process** inside `dlabs-server` and the desktop app (`crates/dlabs-supervisor`, `crates/dlabs-pty`, `crates/dlabs-metrics`, `crates/dlabs-agent`; disabled by `--no-sidecars` or `DLABS_NO_SIDECARS=1`). `dlabs-server runner install` was removed; use `dlabs-server runner status [--json]` and `dlabs-server daemon` to inspect/control supervised units on `127.0.0.1:{ports.runner}`. The section below documents the manifest `daemon` / `schedule` contract and legacy `drunnerd` background.

How `drunnerd` discovers, runs, and supervises package daemons: manifest contract, schedules, scan, split with `daemon:sync`, limits.

One legacy Go daemon, `drunnerd` (`daemons/drunner/`, slug `drunner`, `kind: "core"`), originally ran package daemons discovered from manifests on `127.0.0.1:3034`; in Rust core that role is now handled in-process by `crates/dlabs-supervisor`. Daemons are owned by their package; no per-app plist/systemd units. Legacy launchd templates live in [`30-runtime-paths.md`](30-runtime-paths.md).

## Units

A unit always comes from a **manifest declaration** (no "run executable files" scan). Five sources, scanned in order:

| Source | `asal` |
|---|---|
| `widgets/*/manifest.json` | `widget` |
| `plugins/*/manifest.json` | `plugin` |
| `daemons/*/manifest.json` | `core` |
| `daemons/drunner/units.d/*.json` | `repo` (e.g. `core-self-update`, [`80-updates.md`](80-updates.md)) |
| `storage/daemons/drunner/units.d/*.json` | `runtime` (generated) |

The first three copy `DaemonManager::discover()`'s glob and order.

**Two opposite slug rules** (mixing them raises no error, just an empty runtime dir): the single `"daemon"` block takes its slug from **`manifest.slug`**, not `daemon.name` (`dmigrasid` is slug `dmigrasi`); each `"daemons"` array entry takes its own **`name`**. A slug declared by two manifests holds **both** (error names both paths); no "last wins".

### Field contract

```jsonc
"daemon": {
  "name": "metricsd",                // informational; not the slug for a single block
  "runtime": "go",
  "build": ["go build -o {RUNTIME}/metricsd ."],
  "ready": "{RUNTIME}/metricsd",     // exists = build skipped
  "program": ["{RUNTIME}/metricsd", "-addr", "127.0.0.1:{PORT}"],
  "cwd": "{SOURCE}",
  "env": {},

  "port": 3030,                      // declared, not opened by the runner
  "socket": "{RUNTIME}/x.sock",

  "type": "service",                 // service | oneshot
  "enabled": true,
  "restart": "on-failure",           // always | on-failure | never
  "backoff": { "min": "1s", "max": "60s", "factor": 2 },
  "crashloop": { "restarts": 5, "window": "60s" },
  "requires": ["p2p"],               // start order; stop in reverse
  "stop_signal": "TERM",
  "stop_timeout": "10s",
  "health": {                        // a URL string is also accepted
    "type": "http",                  // http | tcp | unix | exec
    "url": "http://127.0.0.1:{PORT}/healthz",
    "interval": "15s", "timeout": "5s", "grace": "20s",
    "failures": 3,                   // CONSECUTIVE failures before acting
    "on_fail": "restart"             // restart | report
  },
  "log": { "max_size": "10MB", "keep": 3 },

  "schedule": {                      // only for type: oneshot, and required for it
    "cron": "*/5 * * * *",           // or "every": "60s", never both
    "overlap": "skip",               // skip | queue | parallel
    "timeout": "5m"                  // default 1 hour
  }
}
```

Everything is optional except `program`; defaults match launchd (`restart: on-failure` = `KeepAlive{Crashed}`). Exit code 0 counts as normal completion under `on-failure`, so oneshot-style daemons don't crashloop. `port`/`socket` bind nothing; `doctor` uses them for collision checks.

Tokens: `{ROOT}` `{SOURCE}` `{RUNTIME}` `{HOME}` `{UID}` `{PORT}` `{SOCKET}` `{EXE}` `{CARGO_OUT}`.

- `{EXE}` = `.exe` on Windows, else empty. `{CARGO_OUT}` = `target/release`, or `target/{triple}/release` with `--target`. They describe the **build target**, so one command serves native and cross-arch; `GOOS`/`GOARCH`/`CARGO_BUILD_TARGET` are injected by the builder. The runner always uses native values; only release artifacts are cross-arch.
- `{SOURCE}` derives from manifest **location**: package manifests → `{package}/daemon/{slug}`; core manifest → its own folder; `units.d` dropins → `daemons/{slug}`. `{RUNTIME}` is always `storage/daemons/{slug}`. Implemented twice, `DaemonManager::sourceFor()` (PHP) and `unit.DaemonSource()` (Go), kept equal by `fixture/setara-plist-proof.sh`.
- `{PORT}`/`{SOCKET}` come from the block's own `port`/`socket` (one value for argv, env, health). Unknown tokens are **left intact**, never emptied.

> **Adding a token changes a two-reader contract; order is binding.** The live `drunnerd` rebuilds a unit whose manifest uses an unknown token with the token left intact and the unit DIES with `build failed`. Install the new runner binary FIRST (`go build -o storage/daemons/drunner/drunnerd .`, restart runner), then touch the manifest. Parity: `fixture/setara-plist-proof.sh` (`BIN=… bash …`) and `tests/Feature/Console/DaemonTokenParityTest.php`.

### Per-OS differences

A `"windows"` block inside `daemon` shallow-overrides fields on Windows; defaults stay POSIX-shaped, so the manifest is the single source of truth. `unit.gabungVarianOS()` (Go) and `DaemonManager::mergeOsVariant()` (PHP) must agree.

### Service managers (no runner installed)

`App\Support\Daemon\ServiceManager`: `LaunchdServiceManager`, `SystemdServiceManager` (Linux user), `WindowsServiceManager` (Task Scheduler), picked by `PHP_OS_FAMILY`. `App\Support\Daemon\BuildTarget` separates compile target from builder host, so one machine builds deterministic cross-arch/OS artifacts ([`75-native-release.md`](75-native-release.md)).

## Scheduled units

`type: "oneshot"` finishes rather than stays alive: no backoff, health check, or crash-loop counter; a failed run waits for the next schedule. `schedule` is required for it and rejected on `service` units.

- **5-field cron** in the machine's **local time**: `*`, `n`, `a-b`, `*/k`, `a-b/k`, comma lists. Names (`JAN`, `MON`), seconds, and `@daily` are **not** accepted (names parsed to zero would fire at unrequested times). `"every": "60s"` needs no calendar; minimum 1 s.
- Day-of-month and day-of-week follow **Vixie rules**: both restricted (not exactly `*`) means **OR** (`0 0 13 * 5` = every 13th and every Friday).
- Never-firing expressions (`0 0 30 2 *`) are rejected at manifest read.

| `overlap` | Behavior |
|---|---|
| `skip` (default) | tick skipped, logged |
| `queue` | **one** run held; next tick dropped, logged |
| `parallel` | run side by side |

`timeout` kills the **whole process group** on expiry and records the reason. History (start, duration, exit code, signal, reason): `drunnerd riwayat <unit>` / `GET /units/{slug}/riwayat`; output is only in the rotated unit log. `drunnerd run <unit>` runs now without shifting the next schedule.

## What runs, what is held

Discovered units run (a package carries its own setup; requiring an extra command after install means silently dead daemons). Held units:

| Holder | Release with |
|---|---|
| plist `com.dlabs.server-test.daemon.<slug>` exists (launchd would run it at next login; two processes on one port are silent) | `drunnerd ambil-alih <slug>` |
| operator ran `drunnerd kembalikan` (persists across scans, `reload`, `start`) | `drunnerd ambil-alih <slug>` |

The plist gate never holds anything on machines without launchd. `drunnerd stop` stores a marker surviving runner restarts but says nothing about ownership; `start` runs it again.

## Manifest scan

The runner re-reads all five sources every `--jeda-pindai` (default `5s`, `0` disables), installs new units, reinstalls changed ones, stops vanished ones (**artifacts are never deleted**).

- Restart is decided by a normalized fingerprint (argv, cwd, env, stop, requires). Description edits, whitespace, re-saves interrupt nothing; restart/health/log policy updates in place.
- A change must survive **two reads** (editors, `git checkout`, `plugin:install` write non-atomically; a half-written read would stop a healthy daemon). A manifest that stays broken is reported `broken`.
- Declarations are scanned, not source code. Builds come from `php artisan daemon:sync`, `plugin:install`, `widget:install`.
- **`daemon:sync` rebuilds the binary but does NOT restart the process** (binary is outside the fingerprint; `--force` only forces a build). Compare binary time with `ps -o lstart= -p $(pgrep -f <name>)`, then `drunnerd restart <slug>`. Restart is never automatic to avoid cutting critical processes mid-operation.

## Split with Laravel

`php artisan daemon:sync`:

1. Builds all slugs (artifacts must exist first).
2. `POST /reload` to the runner, then `GET /units` for the slugs it holds.
3. Held slugs get no service descriptor and are not touched by the service manager.

Order matters: asking before reload would call a new package's slug free and write a plist, which the runner then refuses to run forever. The runner **never writes plists** (two writers = no authority); recovery is `daemon:sync`. If the runner is installed but silent, `daemon:sync` errors instead of guessing; escape with `--abaikan-runner`. With no runner (fresh install, CI, Docker), `daemon:sync` works as usual via the OS service manager, so `DaemonManager` token substitution must stay equal to the Go reader (`daemons/drunner/fixture/setara-plist-proof.sh`; launchd path, runner supports macOS only there).

## Stated limits

- `requires` guarantees START order, not readiness (health does); a never-healthy predecessor would otherwise hang the dependent forever.
- A health check proves the door is open, not that the unit works.
- A permanently stuck unit needs `grace + failures × (interval + timeout)` (~74 s default), which **exceeds the 60 s crash-loop window**: it can restart-loop without being declared `crashloop`.
- A machine frozen longer than one health interval is never judged (probes forgiven as time jumps, judged on wall clock).
- Copy-truncate log rotation can lose lines (inherited fds; pipes don't survive adoption). Adopted processes can't be `Wait()`ed; death is polled each second.
- `doctor` runs nothing: it can't say whether the program runs, doesn't see ports used outside the runner, and checks only that a schedule parses.
- Schedules: 1-minute cron / 1-second `every` granularity (no seconds field, deliberately). A missed tick runs **once**, not caught up: work that must run per time unit can't rely on this scheduler. Local time; DST gaps/repeats skip or double-fire. `queue` holds at most one. A stuck run holds the next tick until its timeout (default 1 h); tight schedules should set `timeout`. Scheduled runs are not adopted: a run surviving an abrupt runner death is left alive, its record discarded and reported.
- A runner that stops cleanly stops all its units (SIGTERM, `launchctl kickstart -k`, `bootout`), so **rebuilding `drunnerd` cuts every daemon briefly**; adoption applies only to abrupt death (`kill -9`, panic).
- No systemd equivalent of `ambil-alih`/plist (macOS-only).
- **Windows:** the runner works, launchd doesn't. Process groups become **job objects** (`CREATE_NEW_PROCESS_GROUP` + `KILL_ON_JOB_CLOSE`), soft stop is `CTRL_BREAK`, `RLIMIT_NOFILE` is skipped with a log line. Unavailable: `ambil-alih`/`kembalikan` (fail with a clear message), `SIGUSR1`/`SIGUSR2` (rejected at parse), full argv in PID-reuse verification (only executable path; start time separates recycled processes).
