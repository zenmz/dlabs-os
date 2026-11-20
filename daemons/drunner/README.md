# DRunner: DLabsOS process runner

`drunnerd` discovers, runs, supervises, and schedules every package daemon, and serves state over HTTP + SSE. launchd runs only the runner. Read when changing discovery, supervision, scheduling, or proof scripts. Unit contract: [`docs/00-reference/35-process-runner.md`](../../docs/00-reference/35-process-runner.md). Working rules: [`CLAUDE.md`](CLAUDE.md).

## Build & run

```bash
cd daemons/drunner
gofmt -w . && go vet ./... && go test ./... -count=1
go build -o ../../storage/daemons/drunner/drunnerd .
launchctl bootstrap gui/$(id -u) deploy/launchd/com.dlabs.server-test.runner.plist
launchctl bootout   gui/$(id -u)/com.dlabs.server-test.runner
```

The runner's own manifest has no `daemon` block, otherwise it would discover itself as a unit.

## Commands

```
drunnerd serve                     run the runner (single instance; a second exits with code 3)
drunnerd status [--json] [--luring]   --luring reads manifests only, no runner contact
drunnerd start|stop|restart <unit>
drunnerd run <unit>                run a oneshot now; its schedule does not shift
drunnerd logs [-n 200] <unit>      flags BEFORE the unit (Go flags stop at the first positional)
drunnerd riwayat [-n 20] <unit>    start, duration, exit code, cause
drunnerd reload                    reload now, without waiting for the scanner
drunnerd doctor
drunnerd ambil-alih <unit>         move a unit from launchd to the runner
drunnerd kembalikan <unit>         the reverse
```

## Units

One thing the runner runs = one unit. Sources (1-3 mirror the `DaemonManager::discover()` globs):

1. `widgets/*/manifest.json`
2. `plugins/*/manifest.json`
3. `daemons/*/manifest.json`
4. `daemons/drunner/units.d/*.json` (repo dropins)
5. `storage/daemons/drunner/units.d/*.json` (runtime dropins)

- A repo dropin with `"bundle": false` is ignored by the runner and excluded from the release artifact by `core:bundle` (mechanism absent in artifact installs, e.g. `core-self-update` needs git). Unmarked dropins are still filtered by whether their artisan command exists in the artifact tree. See `docs/00-reference/75-native-release.md`.
- Both `"daemon"` (single) and `"daemons"` (array) blocks apply.
- Tokens: `{ROOT} {SOURCE} {RUNTIME} {HOME} {UID}`, plus `{PORT}` and `{SOCKET}` from the block's own `port`/`socket`. Unknown tokens stay intact (an empty replacement yields e.g. `127.0.0.1:`, which fails without mentioning the manifest).
- In `build`, `{ROOT}`, `{SOURCE}`, `{RUNTIME}` are relative to the source folder (cwd = source folder, via shell; paths with spaces do not split). In `program`, `ready`, `cwd`, `env` they stay absolute. PHP counterpart: `DaemonManager::buildTokens()`.
- `{SOURCE}` follows **manifest location**: sources 1-2 → `{package}/daemon/{slug}`, source 3 → the manifest's own folder, sources 4-5 → `daemons/{slug}`. Must match `DaemonManager::sourceFor()`.
- Slug rules differ inside one manifest: a single `"daemon"` block takes `manifest.slug` (not `daemon.name`); each `"daemons"` entry takes its own `name`. E.g. `dmigrasid` is slugged `dmigrasi`, and all artifacts (plist, `storage/daemons/<slug>`) use that slug.

### Unit fields (all optional)

| Field | Default | Notes |
|---|---|---|
| `type` | `service` | `oneshot` runs per `schedule`, no continuous supervision |
| `enabled` | `true` | |
| `restart` | `on-failure` | = launchd `KeepAlive{Crashed}` |
| `backoff` | 1s→60s, x2 | launchd is a flat 5 s |
| `crashloop` | 5 restarts / 60s | launchd retries forever |
| `requires` | none | start order; stop reversed |
| `stop_signal` / `stop_timeout` | `TERM` / 10s | then `SIGKILL` on the whole group |
| `health` | none | legacy URL string or object |
| `health.timeout` / `health.failures` | 5s / 3 | failures are **consecutive** before the unit is stopped |
| `port` / `socket` | none | declarations only (`doctor`, tokens); bind nothing, outside the fingerprint |
| `schedule` | none | required for `oneshot`, rejected for `service`; `cron` **or** `every` |
| `schedule.overlap` | `skip` | `skip` \| `queue` (hold one) \| `parallel` |
| `schedule.timeout` | 1 hour | a run past it dies with its process group |
| `log` | 10MB, keep 3 | |

## What runs, and what is held

Discovered units run with no manual step. Two things hold a unit back, both distinguishable from "undecided":

| Holder | Cause | Release |
|---|---|---|
| launchd plist for the slug still exists | launchd would also run it at login; two processes on one port raise no error | `drunnerd ambil-alih <slug>` (bootout, delete plist, run here) |
| operator ran `kembalikan <slug>` | intent survives `reload` and `start` | `drunnerd ambil-alih <slug>`; then `php artisan daemon:sync --slug=<slug>` for the plist |

Anything unmarked (new package, machine without launchd) runs immediately. `stop` is not releasing: its marker survives runner restarts but claims no ownership, and `start` runs it again. They live in separate `unit_state` columns because the rows look the same but behave differently.

## Scheduled units

`type: oneshot` finishes; it has no backoff, health, or crash-loop counter (a failed run waits for the next schedule).

- 5-field cron, local time, Vixie day-of-month/day-of-week rules (OR when both restricted). Month/day names, seconds field, `@daily` are rejected, as is an expression that never fires (`0 0 30 2 *`).
- `jadwal.Lanjut` is a pure function; the next fire is computed from **now**, not the missed schedule (else a machine that slept overnight bursts hundreds of runs).

## Manifest scanning

The runner rereads all five sources every `--jeda-pindai` (default `5s`, `0` disables), starts new packages, reinstalls changed manifests, stops vanished units.

- A change must **survive two reads** (editors, `git checkout`, `plugin:install` write non-atomically). A manifest that stays broken still passes through and is reported `broken`.
- The runner **never writes a plist**; recovery is `daemon:sync`.
- `php artisan daemon:sync` tells the runner to reload, **then** asks `GET /units`, and skips slugs the runner holds (build still runs; plist and `launchctl` do not). Order matters: asking first would see a new package as free and write a plist the runner then refuses forever. If the runner is installed but silent, `daemon:sync` stops; escape hatch `--abaikan-runner`.

## Stated limits

- `requires` guarantees START order, not readiness (readiness = health check; waiting on a never-healthy predecessor would hang).
- Copy-truncate log rotation can lose lines (pipes do not survive adoption).
- Adopted processes are polled for death every second.
- A permanently stuck unit recovers in `grace + failures × (interval + timeout)` (~74 s by default), which exceeds the 60 s crash-loop window, so it can cycle without being declared `crashloop`. Not handled.
- A machine frozen more often than one health interval is never judged (probes forgiven as time jumps).
- `doctor` runs nothing; port-collision detection reads the declared `port` (argv guess only if none), blind to outside processes.
- Scanned = declarations, not source: `starting` skips build when the `ready` artifact exists, so editing `.go` rebuilds nothing; build is driven by `daemon:sync`/`plugin:install`.
- A lagging tick runs ONCE, not caught up. Local time only; DST-skipped or repeated hours are missed or fire twice.
- `overlap: queue` holds at most one (drops are logged). A stuck run blocks the next tick until its deadline (default 1 hour).
- Scheduled runs are not adopted: survivors of a runner crash are left alive, their record discarded and reported.
- Clean runner stop (SIGTERM, `launchctl kickstart -k`, `bootout`) stops all its units, so **rebuilding `drunnerd` briefly cuts every daemon**. Adoption applies only when the runner dies abruptly (`kill -9`, panic).
- `ambil-alih` and plists are macOS-only.

## Proofs

```bash
go build -o ../../storage/daemons/drunner/drunnerd .    # check its exit code FIRST
fixture/setara-plist-proof.sh
for s in stop-group adopsi reload pindai jadwal crashloop sehat lompat otomatis log urutan doctor; do
  fixture/$s-proof.sh || echo "MERAH: $s"
done
```

All scripts except `setara-plist` run in a fake repo root under `/tmp` with their own port and runtime dir (no contact with launchd or live daemons). `setara-plist-proof.sh` (read-only) matches Go discovery's argv, cwd, env against `DaemonManager::rencana()` and demands equal slug SETS. Each script carries a comparison control (see `CLAUDE.md`).
