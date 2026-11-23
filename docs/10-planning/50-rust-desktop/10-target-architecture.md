# Target architecture

The shape of the finished Rust system: workspace layout, processes, HTTP surface, storage, realtime, background work, MCP, P2P, and the headless server build. Read before writing any Rust; package backends are covered separately in [20-plugin-runtime](20-plugin-runtime.md).

## Process model

```mermaid
flowchart TB
  subgraph APP["DLabsOS.app / DLabsOS.exe (Tauri 2)"]
    WV["System webview: Svelte kernel + package frontends"]
    subgraph CORE["Rust core (tokio runtime, one process)"]
      HTTP["axum server 127.0.0.1:5758: kernel API, package API, static UI, MCP, Pusher WS"]
      HOST["Plugin host (wasmtime): package backends"]
      SVC["Services: p2p (iroh) :3040, metrics :3030, terminal :3031, supervisor, scheduler, job queue, event bus"]
      DB[("SQLite: core.sqlite + one file per package")]
    end
    WV -- "HTTP / SSE / WS on loopback" --> HTTP
    HTTP --> HOST
    HTTP --> SVC
    HOST --> DB
    SVC --> DB
  end
  SIDE["Supervised sidecars: code-server, legacy Laravel (migration only)"]
  SVC --> SIDE
```

- **One process** hosts everything Rust. Tauri owns the window, tray, menu, notifications, deep links, single-instance lock, and updater; the core runs on the same tokio runtime.
- **The UI talks to the core over loopback HTTP**, exactly as the browser does today. This keeps every `fetch`, `EventSource`, WebSocket, and `<iframe>` working unchanged and lets a normal browser open the same workspace.
- **Package backends** run inside the core as WebAssembly components ([20-plugin-runtime](20-plugin-runtime.md)). Native work they need (shell, files, network, P2P) goes through host capabilities.
- **Sidecars** are only third-party programs (code-server) and, during the migration, the legacy Laravel backend. They are supervised by the Rust supervisor with the existing manifest `daemon` contract.

## Repository layout

The Rust workspace lives in the core repo next to Laravel for the whole migration; PHP is deleted at the end.

```text
Cargo.toml                    # workspace root (members below), shared lints and profiles
rust-toolchain.toml           # pinned toolchain + wasm32-wasip2 target
crates/
  dlabs-config/               # config loading: .env compatibility, data dir resolution, paths
  dlabs-db/                   # sqlx pools, migration runner, per-package databases
  dlabs-crypt/                # Laravel-compatible encrypter (import + continued use of APP_KEY data)
  dlabs-http/                 # axum app assembly, origin guard, ApiMessage errors, static UI, boot payload
  dlabs-kernel-api/           # kernel routes now under routes/desktop.php
  dlabs-i18n/                 # catalogs, locale negotiation, translate(key, params)
  dlabs-realtime/             # Pusher-protocol WebSocket server + /broadcasting/auth
  dlabs-events/               # in-process event bus (typed core events + package events)
  dlabs-jobs/                 # durable job queue on SQLite + scheduler (cron/interval)
  dlabs-supervisor/           # sidecar supervision with the manifest daemon contract
  dlabs-p2p/                  # today's daemons/p2p as a library; keeps its HTTP API on :3040
  dlabs-metrics/              # replaces metricsd (same SSE API on :3030)
  dlabs-pty/                  # replaces termd (same WebSocket protocol on :3031)
  dlabs-licensing/            # port of app/Licensing
  dlabs-keyvault/             # port of app/KeyVault
  dlabs-commerce/             # port of app/Commerce
  dlabs-agent-mesh/           # port of app/AgentMesh
  dlabs-mcp/                  # MCP server (rmcp) + tool registry (core + package tools)
  dlabs-plugin-host/          # wasmtime host, capabilities, package install/verify/upgrade
  dlabs-plugin-sdk/           # guest-side SDK crate used by every package backend
  dlabs-legacy/               # strangler reverse proxy + legacy data importer (deleted at the end)
  dlabs-core/                 # wires all crates into one runnable core (used by both apps)
apps/
  desktop/                    # Tauri 2 app (src-tauri/), bundles the built kernel UI
  server/                     # headless binary: same core, no window (VPS, Docker)
wit/
  dlabsos-plugin/             # WIT package for the plugin world (see 20-plugin-runtime)
tests/contract/               # language-neutral HTTP parity cases (see 30-migration-strategy)
```

`daemons/p2p` moves into `crates/dlabs-p2p` with a library target; a thin `p2pd` binary stays available for the Docker test harness until P7.

## HTTP server

- **axum 0.8 on `127.0.0.1:5758`**, bound to loopback only. Server mode binds per config (default loopback; a reverse proxy adds TLS if remote access is wanted).
- **Routes mirror today's paths exactly**: kernel `/api/*`, package `/api/plugins/{slug}/*`, `/mcp/*`, `/broadcasting/auth`, `/storage/*`, `/` (desktop shell), `/up` (health).
- **Middleware order**: request id → tracing → body limit → origin guard (same rules as `VerifyBrowserOrigin`, same error keys) → locale → handler. During migration, a final fallback forwards unknown routes to the legacy backend ([30-migration-strategy](30-migration-strategy.md#strangler-proxy)).
- **Desktop shell `/`** renders the HTML that `workspace/index.blade.php` renders today: Vite manifest asset tags and an inline `window.__DLABS_BOOT__` with the same keys. The built kernel UI is embedded in the binary (`rust-embed`) and served with long-cache headers for hashed assets.
- **Errors** are one type implementing `IntoResponse` that produces the `ApiMessage` JSON (`message`, `key`, `params`) and the status the PHP code used. Validation failures keep Laravel's `422` shape where the UI reads it (check the call site before changing).

## Storage

- **SQLite only**, through `sqlx` (compile-time checked queries, offline mode for CI). WAL mode, `busy_timeout`, foreign keys on.
- **Core database** `core.sqlite` holds core tables (settings, window layout, projects, workspace tasks/workflows, licensing, agent mesh, ...). **Each package gets its own database file** `packages/{slug}/data.sqlite`, opened only by the host on that package's behalf ([20-plugin-runtime](20-plugin-runtime.md#data)).
- **Migrations** are plain SQL files run by `dlabs-db` (`sqlx::migrate!` for core, a host-run migrator for packages), tracked per database. The first migration of each database reproduces today's schema exactly so imported data fits without transformation.
- **Data directory** resolution: `DLABS_DATA_DIR` env, else the OS app-data dir (`~/Library/Application Support/DLabsOS`, `%APPDATA%\DLabsOS`, `$XDG_DATA_HOME/dlabsos`). Never the source tree. Development uses a throwaway data dir seeded from a copy, never the live install ([60-engineering-rules](60-engineering-rules.md#this-machine-is-production)).

## Configuration

- `dlabs-config` reads, in order: built-in defaults, `{data_dir}/config.toml`, environment variables. It also reads a legacy `.env` once at import time and writes the values it still needs (`APP_KEY`, Reverb keys, MCP token, P2P/TURN settings) into `config.toml` with secrets in the OS keychain where available (`keyring` crate), file fallback with `0600` permissions otherwise.
- Every former `config('x.y')` value used by a ported module becomes a typed field; no stringly typed config lookups.

## Realtime (replaces Reverb)

- `dlabs-realtime` implements the subset of the **Pusher Channels protocol** the UI uses through `laravel-echo` + `pusher-js`: `pusher:connection_established`, subscribe/unsubscribe to public and private channels, client events if used, ping/pong, and server-pushed events. Private channel auth is `POST /broadcasting/auth` with the same signature scheme (HMAC-SHA256 of `socket_id:channel` with the app secret).
- It listens on the port the boot payload advertises (today `8081`), so `laravel-echo` config needs no change. Core and packages publish through `dlabs-events`, which fans out to subscribed sockets.

## Background work

- **Event bus** (`dlabs-events`): typed core events (`WindowLayoutUpdated`, `PluginChanged`, `CertRevoked`, `AuthorityEventStored`, mailbox message received, ...) plus package-declared events. Subscribers are core modules and package guests ([20-plugin-runtime](20-plugin-runtime.md#events-jobs-and-mailbox)).
- **Job queue** (`dlabs-jobs`): durable jobs table in `core.sqlite`, at-least-once, retry with backoff, one worker pool. Replaces the Laravel database queue and `queue:listen`.
- **Scheduler**: cron (5-field, Vixie OR rule, as `docs/00-reference/35-process-runner.md` specifies) and interval schedules from manifests; overlap policy `skip|queue|parallel`; runs a core task, a package job export, or a sidecar oneshot.
- **Supervisor** (`dlabs-supervisor`): starts sidecars from manifest `daemon` blocks, health checks, backoff, crash-loop detection, log rotation, and the file-descriptor rule (call `setrlimit` on every start, never trust the inherited limit). Replaces `drunnerd` and the launchd/systemd/Task Scheduler registration.

## P2P

- `dlabs-p2p` runs the existing `p2pd` logic in-process on the shared tokio runtime and keeps its HTTP + SSE API on `127.0.0.1:3040` unchanged, because the browser SDK (`ctx.p2p`) calls it directly.
- Core and packages call it as a Rust API instead of HTTP. The `p2p:listen` artisan bridge (draining the mailbox inbox into Laravel listeners) becomes a direct subscription on the event bus.
- The kernel stays domain-blind: no package semantics in this crate (existing rule).

## MCP

- `dlabs-mcp` serves the MCP endpoints with `rmcp` (streamable HTTP) at the same paths: `POST /mcp/dlabs` with bearer `AICHAT_MCP_TOKEN`, and per-package servers that exist today.
- Tool names, input schemas, and result shapes are kept exactly; package tools come from guest exports ([20-plugin-runtime](20-plugin-runtime.md#mcp-tools)). Guardrails (queued actions, `PluginChanged` session invalidation) per `docs/00-reference/50-workspace/50-mcp-tools.md`.

## AI agents

- The AI chat assistant and coding agent today use the Python Claude Agent SDK. Their Rust replacement drives the **Claude Code CLI in headless mode** (`claude -p --output-format stream-json`, MCP config pointing at `/mcp/dlabs`), which keeps the owner's Claude subscription login (macOS Keychain) working. Direct Anthropic API calls are the fallback for nodes without the CLI. Decision and verification: [70-decisions-and-risks](70-decisions-and-risks.md) D9.

## Desktop shell (Tauri 2)

- **Window**: loads `http://127.0.0.1:5758/` after the core reports ready. Plugins `single-instance`, `updater`, `notification`, `deep-link`, `window-state`, `autostart`, `shell` (sidecars).
- **Capabilities** (Tauri permission system): the webview gets no Tauri IPC commands beyond a small allowlist (open external URL, show notification, app version, quit/restart). Everything else stays HTTP so the browser and the window behave the same.
- **Lifecycle**: start core → wait for `/up` → open window; on quit, stop the scheduler, flush the job queue, stop sidecars in reverse dependency order, close databases.
- **Updates**: signed update manifests (`tauri-plugin-updater`) replace the git-based `core-self-update`. Package updates go through the package installer, not app updates.

## Headless server

`apps/server` links `dlabs-core` without Tauri: same HTTP server, services, and plugin host, configured by `config.toml`/env. It replaces the native bundle (`core:bundle`) and the container image for VPS nodes; the Docker test harness switches to it in P7.

## Cross-platform rules

macOS (arm64, x86_64), Windows (x86_64, arm64 best-effort), Linux (x86_64, arm64) for the server; desktop Linux is best-effort because WebKitGTK lacks parts of WebRTC. No POSIX-only shell calls; paths through `std::path`; process spawning through `tokio::process` with explicit programs and args. See [60-engineering-rules](60-engineering-rules.md).
