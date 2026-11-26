# Decisions, rejected alternatives, open questions, risks

The decisions this plan rests on, with reasons; alternatives that were considered and rejected; questions only the owner can answer; and the risks with their mitigations. Read when a task needs a choice the other docs do not settle. Add new decisions here while the plan is active; at P7 they move into the owning reference docs.

## Adopted decisions

| ID | Decision | Reason |
|---|---|---|
| D1 | Desktop shell is **Tauri 2** with the system webview | Rust core in the same process, small installers, built-in updater/tray/notifications/deep links, and the Svelte UI runs unchanged. |
| D2 | **UI stays Svelte**; only server-side code is rewritten | ~90k lines of working UI; a Rust UI framework would add about a year without user benefit and lose the design system. |
| D3 | **UI talks to the core over loopback HTTP**, not Tauri IPC | Every existing `fetch`, SSE, WebSocket, and iframe keeps working; the same workspace still opens in a normal browser and in server mode. |
| D4 | Package backends are **WebAssembly components** (wasmtime, WASI 0.2, WIT) | One artifact for all OSes, runtime install without rebuilding the app, permission isolation, P2P-friendly size. |
| D5 | **Strangler migration** with Laravel as a temporary sidecar | Always shippable; each module switches with proof (parity suite + shadow) and can roll back by config. |
| D6 | **SQLite stays**, current schema kept as the baseline; packages get their own database file at cutover | Imported data fits without transformation; per-package files enforce ownership and make uninstall clean. |
| D7 | **Laravel encryption format stays** as the at-rest format for existing encrypted columns | No re-encryption of user data; both backends read the same values during the migration. |
| D8 | **Daemons become in-process services** (P2P, metrics, PTY, supervisor); third-party programs stay sidecars | One process to install and update; no launchd/systemd/Task Scheduler registration; code-server is not ours to rewrite. |
| D9 | **AI agents drive the Claude Code CLI in headless mode**, with a direct Anthropic API fallback | There is no Rust Claude Agent SDK; the CLI keeps the owner's subscription login and MCP support. Verified by the P2.6 spike before building on it. |
| D10 | **Headless `dlabs-server`** from the same crates replaces the Docker image and native bundle | VPS peers, presence servers, and the test harness need a node without a window. |
| D11 | Package artifact **`.dlpkg` (`dlabsos-package-v2`)** keeps the existing release signing and DMarket delivery | Only the payload changes; the trust chain and delivery path are already built and audited. |
| D12 | Port first, improve later | Parity can only be proven against unchanged behavior; fixes are separate, smaller tasks. |
| D13 | Remove `dcode.audit_repo` from DCode's `agent_mesh` card instead of porting the Python `audit_runner.py` daemon | Upstream relied on a Python `claude_agent_sdk` sidecar daemon (`dcode-agent/audit_runner.py`) with an `AgentResultReceived` listener; Rust ships pure Rust core without Python daemons (D8/rejected Python). Keep `dlabs-agent-mesh` policy gates intact; remove the unbacked capability from `DCode/manifest.json` and return `503 unavailable` from the runner asks endpoints. |
| D14 | Require prebuilt `frontend/dist` bundles inside every `.dlpkg` package archive that ships a frontend (P3.7) | Rust core has no `RebuildAssetsJob`, and end-user desktops may not have Node/npm installed. Rejecting unbuilt `frontend/` source archives at pack and inspect/install guarantees every installed plugin/widget window opens immediately without a manual or post-install Vite build. |
| D15 | Keep `DMarket` in core scoped to the buyer role (`DMarket/routes.rs`) while ingesting incoming seller-originated order frames (`order-accepted`, `order-approved`, `order-status` rejected/expired) | Interactive seller-side accept, reject, payment-approval, and expiration actions belong to the separate seller/publisher package (and future operational flows), keeping `plugins/DMarket` focused on the verified catalog storefront, buyer order lifecycle, License Center, and `.dlpkg` delivery/installation. |
| D16 | Replace standalone `DMarket` PHP artisan commands (`catalog:catch-up`, CLI order/package wrappers) with daemon + HTTP/WASM flows (keep only `dlabs-server key issue`) | `P2pInbound::sync_feeds()` automatically subscribes to declared `p2p-feeds` extensions (`dmarket-catalog`) with known contacts on boot and periodic drain and replays missing inventory events (U1.4); buyer order and package operations run via HTTP routes rather than duplicating Symfony artisan subcommands in `dlabs-server`. |
| D17 | Collect P2P blob pins solely via the explicit `"pinned-blobs"` package extension with fail-closed pruning (`p2p_pins.rs`, U10.4) | Packages declare `extensions.provides: ["pinned-blobs"]` instead of letting kernel P2P read plugin SQLite tables directly or falling back to filesystem scans; if any declared provider is unloaded or fails, `sync` refuses to prune so attachments/artifacts cannot be lost. |
| D18 | Desktop identity is `DLabsOS`: `productName: "DLabsOS"`, `mainBinaryName: "dlabs-os"`, identifier `id.dlabs.os` | `ef1efbb` had renamed the app to "Dlabs OS", which matched neither the brand nor the docs; no release was ever published, so no install has to migrate. Fixing the binary name keeps the bundle (`DLabsOS.app`) and the Windows install folder tied to the brand while scripts, services, and docs keep running `dlabs-os`. |

## Rejected alternatives

- **Big-bang rewrite** (build the whole Rust system, then switch): no releasable product for a year, no way to prove parity module by module, all risk at the end.
- **Rust UI framework (Dioxus, Slint, egui, Leptos)**: rewrites ~90k lines of UI and the design system for no user-visible gain.
- **Electron**: ships Chromium plus Node per app (~150 MB), and the backend would still need Rust; Tauri gives the same model with the system webview.
- **Native Rust plugins as dynamic libraries (`cdylib`, `abi_stable`)**: no stable Rust ABI, a build per OS and architecture for every package, no isolation, and an incompatible compiler version breaks loading.
- **Native plugins as separate processes per package**: per-OS builds, many processes, and IPC plumbing per package; kept only as the escape hatch.
- **Packages compiled into the app**: every package change would need an app release, breaking per-package repos and DMarket delivery.
- **JavaScript/TypeScript backends for packages** (Deno or a QuickJS runtime): contradicts the goal of Rust everywhere and adds a second backend language to maintain.
- **Extism instead of the component model**: simpler, but no typed interfaces (WIT) and a weaker story for streaming HTTP; the component model is the standard path for wasmtime.
- **PostgreSQL or another server database**: single-user local app; SQLite is already the store and needs no service.
- **Tauri IPC for all API calls**: forces a rewrite of every UI call and breaks the browser/server mode.
- **Rewriting code-server**: third-party product; supervising it is enough.

## Open questions for the owner

| ID | Question | Blocks |
|---|---|---|
| Q1 | Apple Developer ID (signing + notarization) and Windows code-signing certificate: who buys and holds them? | P0.8 signed builds, P7.5 |
| Q2 | Where are updates hosted (`git.dlabs.id` releases, a static bucket, or P2P)? | P0.8 updater, P6.2 |
| Q3 | Is Linux desktop in scope for 1.0, or server only? | P0.7 Linux checks, P6.2 targets |
| Q4 | Minimum OS versions (proposed: macOS 13, Windows 10 22H2) | P0.8 |
| Q5 | Team size and whether package maintainers port their own packages | Schedule in the workplans |
| Q6 | Feature freeze policy per package during its port (proposed: no new features from inventory to cutover) | P5 |
| Q7 | Is the direct Anthropic API fallback wanted, or CLI only? | P2.6 |

Agents do not guess answers: a task blocked on one of these is marked `blocked: Qn` and work continues elsewhere.

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Screen sharing (`getDisplayMedia`) or other WebRTC parts fail in WKWebView | DChat calls degrade in the desktop app | P0.7 spike before anything depends on it; fallback opens calls in the system browser. |
| WASM component tooling (WASI 0.2/0.3, async) changes under us | Rework of the host and SDK | Pin wasmtime and WIT versions; host supports current and previous WIT major; upgrades are planned tasks, not drive-bys. |
| Capabilities too narrow for a package (DWebEnv, DCode) | Package cannot be ported as a guest | Inventory before P3.5; elevated verbs; native sidecar escape hatch with a written reason. |
| Parity gaps not caught by tests (JSON details, timing, side effects) | UI bugs after cutover | Coverage gate, shadow mode with diff log, soak period with config rollback. |
| Two writers on the shared SQLite during the migration | Lock contention, `database is locked` errors | WAL + busy timeout, P1.1 concurrency test, package tables moved at cutover. |
| Crypto incompatibility | Peers, licenses, or vaults fail to verify or open | PHP-generated vectors for every format, round trips in both directions, no algorithm changes. |
| Keychain-sensitive CLIs fail when spawned from the app | AI chat and coding agent lose login | Spawn without fork-only paths (P0.3), verified in the P2.6 spike from the packaged app. |
| Package frontends lose shared state when loaded as separate bundles (two Svelte runtimes) | Broken reactivity, duplicated stores | Import map with one shared runtime; P3.7 acceptance uses an existing complex package. |
| Feature work continues in PHP during a port | Moving target, double work | Q6 freeze policy; ports scheduled per package; shadow diff catches drift. |
| Effort underestimated | Schedule slip | P3.11 re-estimate from measured pilots; phases are independently releasable, so the plan can pause after any wave with a working product. |
| Owner's production machine disturbed by development | Data loss or downtime | Dev profile ports, copied data, no service changes without approval ([60-engineering-rules](60-engineering-rules.md#this-machine-is-production)). |
