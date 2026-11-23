# Dev Profile Port Scheme and Legacy Sidecar Configuration (2026-11-23)

Port layout, collision isolation rules, and legacy environment overrides required for running the DLabsOS development stack alongside a production instance.

## Context and Goal

The development machine is production: it runs the owner's active DLabsOS node under launchd, with Octane on port 5758, `drunnerd` on 3034, and `p2pd` on 3040. Running a development instance of the new Rust core and supervised legacy sidecars on default ports would collide with live services, potentially corrupting production SQLite databases or hijacking daemon listeners.

To guarantee zero port collision, the `dev` profile applies an offset of **`+10000`** across all standard services.

## Port Layout Reference

| Service | Component / Daemon | Production Port | Dev Port (`+10000`) | Owning Configuration / Manifest |
|---|---|---|---|---|
| **Core** | Rust gateway / HTTP proxy | `5758` | `15758` | `dlabs-config`, `DLABS_PORT_CORE` |
| **Legacy** | FrankenPHP / Octane sidecar | `5760` | `15760` | `deploy/launchd`, `SERVER_PORT` |
| **Realtime** | Reverb / `dlabs-realtime` | `8081` | `18081` | `config/reverb.php`, `REVERB_PORT` |
| **P2P** | `p2pd` (iroh mesh fabric) | `3040` | `13040` | `daemons/p2p/manifest.json`, `P2P_DAEMON_BASE` |
| **Metrics** | `metricsd` (host telemetry) | `3030` | `13030` | `widgets/Metrics/manifest.json`, `METRICS_DAEMON_BASE` |
| **PTY** | `termd` (terminal daemon) | `3031` | `13031` | `plugins/DCode/manifest.json` |
| **Runner** | `drunnerd` (process supervisor)| `3034` | `13034` | `daemons/drunner/manifest.json`, `DRUNNER_URL` |
| **AI Chat** | `aichatd` (FastAPI / Agent SDK) | `3037` | `13037` | `widgets/AiChat/manifest.json` |
| **Code Server** | `code-server` web IDE | `3050` | `13050` | `plugins/DCodeServer/manifest.json` |

## Required Legacy Sidecar Settings

When running a legacy Laravel sidecar inside a development worktree (such as `../core-rust-dev`), the following settings in its `.env` must be adjusted to match dev ports:

### 1. `APP_URL`
- **Default:** `http://localhost:5758`
- **Dev:** `http://localhost:15758`
- **Reason:** The user browser communicates exclusively with the Rust gateway on loopback dev port 15758. Generated URLs (assets, redirects, email links) must point to the gateway rather than the backend sidecar.

### 2. `SERVER_PORT`
- **Default:** `5758`
- **Dev:** `15760`
- **Reason:** FrankenPHP / Octane listens on port 15760. The Rust strangler proxy forwards unported routes to `127.0.0.1:15760`.

### 3. `REVERB_PORT` and `REVERB_SERVER_PORT`
- **Default:** `8081`
- **Dev:** `18081`
- **Reason:** `reverb:start` must bind to port 18081, and `window.__DLABS_BOOT__` advertises port 18081 so client WebSocket connections reach the dev realtime server.

### 4. `P2P_DAEMON_BASE` and `P2P_DAEMON_BASE_PUBLIC`
- **Default:** `http://127.0.0.1:3040`
- **Dev:** `http://127.0.0.1:13040`
- **Reason:** Directs P2P HTTP and SSE interactions from the legacy backend and browser to the dev instance of `p2pd`.

### 5. `DRUNNER_URL` and `DRUNNER_ADDR`
- **Default:** `http://127.0.0.1:3034`
- **Dev:** `http://127.0.0.1:13034`
- **Reason:** Prevents process control commands from communicating with the production `drunnerd` process.

### 6. `METRICS_DAEMON_BASE` and `METRICS_DAEMON_BASE_PUBLIC`
- **Default:** `http://127.0.0.1:3030`
- **Dev:** `http://127.0.0.1:13030`
- **Reason:** Directs metrics sampling and SSE queries to the dev metrics daemon.

### 7. `AICHAT_MCP_URL`
- **Default:** `http://127.0.0.1:5758/mcp/dlabs`
- **Dev:** `http://127.0.0.1:15758/mcp/dlabs`
- **Reason:** AI agents must reach the MCP server via the dev gateway loopback.

### 8. Daemon `--allow-origin` Flags
- Daemons validating browser origins (`metricsd`, `p2pd`, `termd`) must be invoked with `--allow-origin http://localhost:15758` and `http://127.0.0.1:15758` (in addition to Tauri's `tauri://localhost` and `dlabsos://`).

## Tooling: `cargo xtask dev-legacy-env`

To automate generating a configured `.env` for the dev worktree:

```bash
# Generate and write directly to ../core-rust-dev/.env (if directory exists) or .env.dev:
cargo xtask dev-legacy-env

# Or specify a custom output path:
cargo xtask dev-legacy-env --out /path/to/dev/worktree/.env

# Or inspect the output on stdout:
cargo xtask dev-legacy-env --stdout
```
