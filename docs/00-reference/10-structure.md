# Repository Structure

Repository layout for DLabsOS 1.0 (pure Rust core).

## Top-Level Folders

```text
.
├── apps/
│   ├── desktop/             # Tauri 2 native desktop application shell
│   └── server/              # Headless server binary and operator CLI (dlabs-server)
├── crates/
│   ├── dlabs-agent/         # Claude Code CLI orchestration and agent management
│   ├── dlabs-agent-mesh/    # Multi-node agent mesh and routing contracts
│   ├── dlabs-commerce/      # Order verification, commerce, and signing primitives
│   ├── dlabs-config/        # Configuration loader, profile resolution (dev, production)
│   ├── dlabs-contract/      # Parity contract runner and verification testsuite
│   ├── dlabs-core/          # Core coordinator, services, and legacy importer
│   ├── dlabs-crypt/         # Envelope encryption, AES-256-CBC, argon2, key management
│   ├── dlabs-db/            # SQLite pool, baseline migrations, and schema splitting
│   ├── dlabs-events/        # In-process domain event bus and pub/sub channels
│   ├── dlabs-http/          # Axum HTTP routes, static asset serving, and middleware
│   ├── dlabs-i18n/          # Translation catalogs, locale negotiation, and formatting
│   ├── dlabs-jobs/          # SQLite-backed async background job queue and scheduler
│   ├── dlabs-keyvault/      # Key custody, machine identification, and security envelopes
│   ├── dlabs-licensing/     # Trust chain validation, offline licensing, and trial gates
│   ├── dlabs-mcp/           # Model Context Protocol server tools and adapters
│   ├── dlabs-metrics/       # In-process system metrics sampling, SSE telemetry, battery & AI usage host readers
│   ├── dlabs-p2p/           # Embedded libp2p/iroh node, mailbox, and presence
│   ├── dlabs-plugin-host/   # wasmtime WebAssembly package execution and capability gates
│   ├── dlabs-plugin-sdk/    # Rust SDK and WIT macros for building plugin guests
│   ├── dlabs-pty/           # Portable pseudo-terminal service and WebSocket bridge
│   ├── dlabs-realtime/      # WebSocket broker and event broadcasting
│   ├── dlabs-supervisor/    # Process supervisor and sidecar health monitoring
│   └── xtask/               # Workspace build automation and release workflows
├── plugins/                 # Installed and built-in packages (WASM guest + Svelte frontend)
├── widgets/                 # Workspace widgets (AiChat, Metrics, etc.)
├── resources/               # Svelte workspace frontend, design system components, CSS
├── public/                  # Static entrypoints, icons, and compiled build outputs (public/build/)
├── tests/
│   └── contract/            # Language-agnostic YAML contract test cases
└── docs/                    # Architectural and operational reference documentation
```

A raw checkout behaves like a packaged install: only `"protected": true` packages (the defaults) load and appear in
the launcher, because `plugins/` and `widgets/` are also the working tree. Packages the owner installs into the data
directory always load. To work on a non-default checkout package, name it in `DLABS_ENABLE_PACKAGES` (comma-separated
slugs, e.g. `dcode,dnote`); `DLABS_ALL_PACKAGES=1` loads everything.
