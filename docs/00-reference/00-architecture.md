# Architecture

Components, request flow, layering rules of the DLabsOS 1.0 native Rust core. Layout: [`10-structure.md`](10-structure.md); schema: [`20-database.md`](20-database.md).

## Components

| Component | Form | Role |
|---|---|---|
| Desktop App | Tauri 2 (`apps/desktop`) | Native desktop shell running embedded webview + Rust core in the same process |
| Server Binary | Native Rust (`apps/server`) | Headless server and operator CLI for VPS, container, and test environments |
| HTTP Gateway | Axum (`crates/dlabs-http`) | Loopback HTTP core, REST APIs, static asset serving, and plugin dispatch |
| Internal DB | SQLite (`crates/dlabs-db`) | Core application state (`core.sqlite` / `database.sqlite`) via `sqlx` + WAL |
| Frontend | Svelte 5 + Tailwind 4 + Vite | Island architecture personal workspace; desktop at `/` ([`50-workspace/README.md`](50-workspace/README.md)) |
| In-Process P2P | libp2p / iroh (`crates/dlabs-p2p`) | Node-to-node fabric: mailbox, pubsub topic, CRDT doc, append-only feed |
| In-Process Metrics | Native Rust (`crates/dlabs-metrics`) | CPU/RAM/disk sampling, SQLite ring buffer, SSE streaming |
| In-Process PTY | Portable PTY (`crates/dlabs-pty`) | Cross-platform pseudo-terminal streaming over WebSocket |
| In-Process Supervisor | Native Rust (`crates/dlabs-supervisor`) | Process management and sidecar health monitoring |
| Package Runtime | wasmtime / WASI 0.2 (`crates/dlabs-plugin-host`) | Sandboxed WebAssembly guest execution for plugin backends |
| Background Jobs | SQLite-backed (`crates/dlabs-jobs`) | In-process asynchronous task execution and scheduling |
| OS notifications | `notify-rust` (`crates/dlabs-http/src/os_notify.rs`) | Native banners and the call ringtone when no workspace page has focus ([`50-workspace/45-notifications.md`](50-workspace/45-notifications.md)) |

## Request flow

```mermaid
flowchart LR
    U[Browser / WebView] -->|http://localhost:5758| AX[Axum HTTP Core]
    AX -->|sqlx| DB[(SQLite Database)]
    AX -->|in-process| P2P[dlabs-p2p Node]
    AX -->|in-process| MET[dlabs-metrics Service]
    AX -->|in-process| PTY[dlabs-pty Service]
    AX -->|in-process| JOBS[dlabs-jobs Queue]
    AX -->|wasmtime WASI 0.2| WASM[Plugin WASM Guest]
    P2P <-->|QUIC / Wire| PEER[Other DLabsOS Peer Node]
```

## Architectural Decisions Adopted in 1.0

- **D1: Desktop Shell is Tauri 2.** Single native binary, minimal footprint, system webview, built-in updater, system tray, and native deep linking (`dlabsos://`).
- **D2: Svelte 5 Island Workspace.** The entire frontend remains Svelte with standard ES module imports, avoiding massive UI rewrites.
- **D3: Loopback HTTP Architecture.** The UI communicates with the core over loopback HTTP (`127.0.0.1:5758`), ensuring identical behavior across desktop and headless server modes.
- **D4: Sandboxed WebAssembly Packages.** Package backends run as WebAssembly components under `wasmtime` with explicit capability permissions (filesystem scopes, network hosts, elevated processes).
- **D6: Dedicated Core & Package Databases.** Core tables remain in `core.sqlite`, while package data resides in isolated per-package SQLite databases (`plugins/{slug}/database.sqlite`).
- **D7: Compatible AES-256-CBC Encryption.** Sensitive data at rest remains compatible with standard authenticated envelope encryption via `dlabs-crypt`.
- **D8: In-Process Core Services.** P2P, metrics, supervisor, and terminal services run as in-process Rust services, eliminating external daemon registration on macOS `launchd`, Linux `systemd`, or Windows Services.
- **D10: Unified Headless `dlabs-server`.** Built from the same workspace crates as the desktop binary, supporting headless deployments, automated migrations, and operator maintenance.
- **D11: Standard `.dlpkg` Packages.** Distribution artifact uses `.dlpkg` format (`dlabsos-package-v2`) with cryptographic manifest validation.
