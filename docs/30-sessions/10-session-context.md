# Session context: DLabsOS (server.test)

Operational context for this machine not covered by `00-reference/`: `.env` for managed project DBs, Supervisor log paths, and recovery playbooks. Read before touching Supervisor, Octane, or `bin/install.sh`. Structure, schema, architecture, and feature map are in `00-reference/` (index: [`../README.md`](../README.md)); do not duplicate them here.

## Project

- **Name:** DLabsOS, personal workspace/desktop ([`../00-reference/50-workspace/README.md`](../00-reference/50-workspace/README.md)).
- **Repo:** `/Users/dlabs/projects/server.test`; machine user `dlabs`; target platform macOS + Homebrew (`/opt/homebrew`).
- Components and stack: [`../00-reference/00-architecture.md`](../00-reference/00-architecture.md). Binary paths, PHP-FPM ports, sudoers whitelist: [`../00-reference/30-runtime-paths.md`](../00-reference/30-runtime-paths.md).

## This machine is production

The same machine serves the panel and real workloads. Do not run `bin/install.sh` without review, and do not restart Supervisor, MariaDB, or PostgreSQL during productive hours: a wedged supervisor saturates the Octane workers and takes the panel down. Validate service actions with reversible, light ones (`redis start/stop`, `nginx reload`).

## `.env`: connections to managed project databases

Separate from the app's own SQLite ([`../00-reference/20-database.md`](../00-reference/20-database.md)). `DatabaseService` uses these to reach the MariaDB/PostgreSQL servers that host each project's databases:

```
DB_CONNECTION=sqlite

PROJECT_MYSQL_HOST=127.0.0.1
PROJECT_MYSQL_PORT=3306
PROJECT_MYSQL_USERNAME=root
PROJECT_MYSQL_SOCKET=/tmp/mysql.sock

PROJECT_PGSQL_HOST=127.0.0.1
PROJECT_PGSQL_PORT=5432
PROJECT_PGSQL_USERNAME=dlabs
```

The control plane does not depend on services it manages: production `.env` uses `SESSION_DRIVER=file`, `CACHE_STORE=file`, `QUEUE_CONNECTION=database`, so stopping Redis from the panel cannot take the app down (see [`../00-reference/00-architecture.md`](../00-reference/00-architecture.md)).

## Supervisor

- Conf location: see [`../00-reference/30-runtime-paths.md`](../00-reference/30-runtime-paths.md). Logs: `storage/logs/supervisor/{program_name}.{out|err}.log`.
- Program naming: `server_manager_project_{project_id}_{process_name}`; commands wrapped as `/bin/zsh -lc '{command}'`.
- Native confs (managed by `SupervisorService::sync()`) are written to `storage/supervisor/conf.d/` (mirrors `storage/nginx/`), not to `/opt/homebrew/etc/supervisor.d/`. The latter holds hand-authored per-project confs (read-only to the app; see `is_external` in `ProjectProcess`). `supervisord.conf` includes BOTH folders.

## Recovery: wedged supervisord and Octane will not start

Two linked failures that both take down the panel `:5758`. Nginx and the sites it serves are unaffected.

**1. supervisord wedged** (socket exists, no response, `supervisorctl` hangs). Chain: `DashboardController::servicesStatus` calls supervisor for `process_summary`, so each status request hangs until `Process::timeout` (~5 s); with four Octane workers the panel saturates and stops answering.

```bash
pkill -9 -f supervisor/bin/supervisord
rm -f /opt/homebrew/var/run/supervisor.sock
brew services start supervisor
supervisorctl -c /opt/homebrew/etc/supervisord.conf status   # must answer
```

**2. Octane crash-loop "Port already in use".** Almost always an orphan **frankenphp** (ppid 1) still holding port 2019/5758, not an env or code problem.

```bash
pkill -9 -f frankenphp
lsof -iTCP:5758 -iTCP:2019 -sTCP:LISTEN     # must be empty
launchctl kickstart -k gui/$(id -u)/com.dlabs.server-test
```

## Machine setup (`bin/install.sh`)

Idempotent macOS + Linux setup (the script is the source of truth; `www.conf` is backed up once to `www.conf.bak`). `server.test` is served by Octane/FrankenPHP via launchd (macOS only), not nginx; nginx serves the managed project vhosts. Paths/plist: [`../00-reference/30-runtime-paths.md`](../00-reference/30-runtime-paths.md); lifecycle via `deploy/service.sh`; dev server: root [`../../README.md`](../../README.md).
