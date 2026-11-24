# Workplan: platform phases P0-P4

Executable task list for the desktop shell, Rust core, runtime services, plugin runtime, and platform domains. Package ports and the final cutover are in [41-workplan-packages](41-workplan-packages.md). How to pick and close tasks: [README](README.md#how-an-agent-executes-this-plan).

Task fields: **Status** (`todo`, `doing`, `done`, `blocked: reason`), **Depends on**, **Read**, **Do**, **Acceptance**, **Verify**. Every task also meets the [definition of done](README.md#definition-of-done-every-task).

## Phase overview

| Phase | Result | Estimate |
|---|---|---|
| P0 | Desktop app that wraps today's stack behind a Rust proxy; installers; webview proven | 1-2 person-months |
| P1 | Rust core foundation: DB, crypto, HTTP, contract tests, i18n, kernel API, realtime, jobs | 3-4 person-months |
| P2 | In-process services: P2P, metrics, PTY, supervisor, agent runtime | 2-3 person-months |
| P3 | Plugin runtime: WASM host, capabilities, SDK, frontend bundles, installer, two pilots | 3-4 person-months |
| P4 | Licensing, KeyVault, Commerce, Agent Mesh, MCP, remaining core | 3-4 person-months |

```mermaid
flowchart LR
  P0 --> P1 --> P3 --> P5
  P1 --> P2 --> P5
  P1 --> P4 --> P5
  P3 --> P4
  P5 --> P6 --> P7
```

## P0 - Desktop shell around the existing app

### P0.1 Cargo workspace and toolchain
- **Status:** done
- **Depends on:** -
- **Read:** [10-target-architecture](10-target-architecture.md#repository-layout), [60-engineering-rules](60-engineering-rules.md)
- **Do:**
  1. Add root `Cargo.toml` (workspace, `resolver = "3"`, shared `[workspace.package]`, `[workspace.dependencies]`, `[workspace.lints]` from 60-engineering-rules) and `rust-toolchain.toml` (stable pinned to the version on the dev node, components `rustfmt clippy`, targets `wasm32-wasip2`).
  2. Create empty crates `dlabs-config`, `dlabs-http`, `dlabs-legacy`, `dlabs-supervisor`, `dlabs-core`, `xtask`, and binaries `apps/server`, `apps/desktop` (desktop added in P0.6).
  3. Leave `daemons/p2p` as its own workspace for now (moved in P2.1). Add `target/` handling to `.gitignore` if missing.
  4. Add `.gitea/workflows/rust.yml`: fmt check, clippy `-D warnings`, `cargo test --workspace` on the existing `vps-amd64` runner. Add `cargo deny check` with a `deny.toml` (licenses: MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, MPL-2.0; deny unknown registries).
  5. Add Makefile targets `rust-check` and `rust-test` that run the same commands.
- **Acceptance:** workspace builds; CI workflow file is valid; `daemons/p2p` still builds by itself.
- **Verify:** `cargo build --workspace && make rust-check && (cd daemons/p2p && cargo build)`

### P0.2 Configuration, data dir, and dev profile
- **Status:** done
- **Depends on:** P0.1
- **Read:** [10-target-architecture](10-target-architecture.md#configuration), [60-engineering-rules](60-engineering-rules.md#this-machine-is-production), `docs/00-reference/30-runtime-paths.md`
- **Do:**
  1. `dlabs-config`: typed `Config` (data dir, port layout, legacy path, log level), layered defaults → `config.toml` → env (`DLABS_*`). Data dir per OS via `directories`.
  2. Port layout struct with every port the system uses (5758 core, 5760 legacy, 8081 realtime, 3040 p2p, 3030 metrics, 3031 pty, 3034 runner, 3037 ai chat, 3050 code-server). Profile `dev` adds `+10000` to every port, so a dev instance never collides with the owner's live install.
  3. Document in a research note which legacy settings must change for a legacy sidecar to run on dev ports (`APP_URL`, `SERVER_PORT`, `REVERB_PORT`, daemon `--allow-origin` flags, p2p port, runner port) and produce `xtask dev-legacy-env` that writes a `.env` for a dev worktree from those rules.
- **Acceptance:** `apps/server --print-config` shows resolved values; dev profile values differ from the live ones on every port; the research note lists every port and how it is overridden.
- **Verify:** `cargo test -p dlabs-config && cargo run -p dlabs-server -- --profile dev --print-config`

### P0.3 Minimal supervisor
- **Status:** done
- **Depends on:** P0.1
- **Read:** `docs/00-reference/35-process-runner.md`, `daemons/drunner/` (Go source, the behavior to match)
- **Do:** `dlabs-supervisor` with: start a child with program, args, env, cwd; stdout/stderr to rotating log files; restart with exponential backoff and crash-loop stop; HTTP or TCP health check; graceful stop with timeout then kill; children die with the parent (Unix process group + `PR_SET_PDEATHSIG` on Linux, kill on drop on macOS, Job Object with `KILL_ON_JOB_CLOSE` on Windows); raise `RLIMIT_NOFILE` and apply it to every child (the inherited soft limit is not enough). Spawn without `fork()`-only paths on macOS (std `Command` uses `posix_spawn`; never add `pre_exec`) so Keychain-sensitive CLIs keep working.
- **Acceptance:** unit tests for backoff, crash loop, health, stop timeout; an integration test that starts and stops a small test binary on every OS in CI where available.
- **Verify:** `cargo test -p dlabs-supervisor`

### P0.4 Strangler proxy
- **Status:** done
- **Depends on:** P0.2
- **Read:** [30-migration-strategy](30-migration-strategy.md#strangler-proxy)
- **Do:** axum server on the core port; `dlabs-legacy` forwards everything to the legacy port with streaming bodies, hop-by-hop header stripping, `X-Forwarded-*`, unchanged `Host`/`Origin`; parse `ownership.toml` (all modules `legacy` for now); `force_legacy` override; health endpoint `/_core/up` that reports core and legacy health. WebSocket upgrades are not proxied (Reverb has its own port).
- **Acceptance:** tests with a fake upstream: SSE stream arrives event by event, 10 MB upload streams without buffering the whole body in memory, headers pass through, upstream down → `502` with `ApiMessage` key `core.legacy_unavailable`.
- **Verify:** `cargo test -p dlabs-legacy -p dlabs-http`

### P0.5 Legacy stack as supervised sidecars
- **Status:** done
- **Depends on:** P0.3, P0.4
- **Read:** `docs/00-reference/30-runtime-paths.md` (Octane, queue, Reverb, p2p-listen, runner sections), `deploy/launchd/`
- **Do:** `dlabs-core` legacy profile that starts, in order: Octane on the legacy port (FrankenPHP on POSIX, RoadRunner on Windows, same flags as the launchd plist except port), `queue:work database`, `reverb:start`, `p2p:listen`, and `drunnerd` (which keeps running package daemons until P2). Wait for each health check before the next. Use a dev worktree (`git worktree add ../core-rust-dev`) with a copied database and the `.env` from `xtask dev-legacy-env`.
- **Acceptance:** with the dev profile, the full workspace works through the Rust proxy in a browser: desktop boots, windows open, a plugin lists data, a mutation saves, window layout syncs between two tabs (Reverb), P2P status loads, no console errors. The owner's live install is untouched.
- **Verify:** `cargo run -p dlabs-server -- --profile dev` then the browser checklist above; list it with results in the PR.

### P0.6 Tauri desktop app
- **Status:** done
- **Depends on:** P0.5
- **Read:** [10-target-architecture](10-target-architecture.md#desktop-shell-tauri-2)
- **Do:** `apps/desktop` with Tauri 2: run `dlabs-core` on the Tauri tokio runtime; show a splash until `/_core/up` is healthy; main window loads `http://127.0.0.1:{core_port}/`; plugins `single-instance`, `window-state`, `notification`, `autostart`, `deep-link` (`dlabsos://`); tray with Open/Quit; graceful shutdown of sidecars on quit; Tauri capability file granting only the allowlisted commands (open external URL, notify, app version, restart).
- **Acceptance:** `cargo tauri dev` opens the workspace on macOS; second launch focuses the first window; quitting leaves no child process running (`ps`/Task Manager check).
- **Verify:** `cargo tauri dev --profile dev` (or equivalent config) and the browser checklist from P0.5 inside the app window.

### P0.7 Webview compatibility spike
- **Status:** done
- **Depends on:** P0.6
- **Read:** [70-decisions-and-risks](70-decisions-and-risks.md#risks)
- **Do:** inside the app window on macOS (WKWebView) and Windows (WebView2), test and record: boot, window drag/resize, `EventSource` to p2p, WebSocket to realtime and the terminal daemon, `iframe` to code-server, file upload by drag-and-drop, file download (export a document), clipboard read/write, `getUserMedia` (camera, microphone; add `NSCameraUsageDescription`, `NSMicrophoneUsageDescription`), `getDisplayMedia` (screen share), a DChat call between the app and a browser peer, notifications, keyboard shortcuts (Cmd/Ctrl+W, Cmd+Q, Cmd+K) versus the app menu, `window.open` and external links.
- **Acceptance:** `docs/20-research/YYYYMMDD-webview-compat.md` with pass/fail per item per OS, and a workaround or decision for every failure (for example: open calls in the system browser, or intercept `window.open`).
- **Verify:** the research doc exists and covers every item.

### P0.8 Installers, signing, updater
- **Status:** done
- **Depends on:** P0.6
- **Read:** `docs/00-reference/75-native-release.md`
- **Do:** ship the legacy native bundle (`core:bundle` output for the target) as a Tauri resource so the P0 app needs no PHP on the machine; build `.dmg` (arm64 and x86_64) and Windows NSIS installer; generate the updater key pair (private key into DVault, never into the repo); updater endpoint config; signing and notarization steps scripted in `xtask release`, reading credentials from env.
- **Acceptance:** unsigned installers build on each OS; signed builds are `blocked: owner credentials` until the Apple Developer ID and Windows certificate exist (see [open questions](70-decisions-and-risks.md#open-questions-for-the-owner)).
- **Verify:** `cargo tauri build` on macOS and Windows; installed app passes the P0.5 checklist on a clean user account.

### P0.9 Owner switchover on the production node
- **Status:** blocked: needs owner approval
- **Depends on:** P0.7, P0.8
- **Do:** with the owner present: back up the database and `storage/`; unload the launchd agents listed in `docs/00-reference/30-runtime-paths.md`; install the app pointing at the existing install; verify; document rollback (reload the plists, remove the app).
- **Acceptance:** owner confirms daily use works in the app for one week.

## P1 - Rust core foundation

### P1.1 Database layer
- **Status:** done
- **Depends on:** P0.2
- **Read:** [30-migration-strategy](30-migration-strategy.md#data-ownership-during-the-migration), `docs/00-reference/20-database.md`
- **Do:** `dlabs-db` with sqlx SQLite pools (WAL, `busy_timeout`, `foreign_keys`), opening the legacy database in legacy mode; `xtask dump-schema` that runs `php artisan migrate:fresh` on a temp file and writes `tests/contract/schema/legacy.sql`; test helper creating a database from that schema plus a fixture SQL; `cargo sqlx prepare` workflow documented and wired into `rust-check`.
- **Acceptance:** concurrent write test between Rust and a PHP process on the same file shows no `database is locked` errors under 50 parallel writes.
- **Verify:** `cargo test -p dlabs-db && cargo xtask dump-schema`

### P1.2 Contract test runner
- **Status:** done
- **Depends on:** P1.1, P0.4
- **Read:** [30-migration-strategy](30-migration-strategy.md#parity-contract-tests)
- **Do:** `crates/dlabs-contract` (binary `dlabs-contract`): YAML case loader, matchers, fixtures, `--target laravel|rust`, database assertions, broadcast assertions (stub until P1.10), `coverage --module` against `route:list --json`, and the proxy recording mode (`DLABS_RECORD=1`) with redaction.
- **Acceptance:** 10 seed cases for existing kernel routes pass on `--target laravel`; coverage report lists uncovered routes for a module.
- **Verify:** `cargo run -p dlabs-contract -- --target laravel tests/contract/kernel`

### P1.3 Laravel-compatible crypto
- **Status:** done
- **Depends on:** P0.1
- **Read:** [30-migration-strategy](30-migration-strategy.md#laravel-encrypted-data), [50-porting-playbook](50-porting-playbook.md#crypto)
- **Do:** `dlabs-crypt`: Laravel encrypter (encrypt/decrypt, previous keys, serialized-scalar detection), bcrypt `$2y$` verify/hash (PIN lock uses `Hash::make`), `xtask crypto-vectors` that asks PHP to produce vectors into `crates/dlabs-crypt/tests/vectors/*.json`. Re-check the list of encrypted columns and direct `Crypt::` calls and update the migration strategy doc.
- **Acceptance:** all PHP vectors decrypt in Rust; Rust-encrypted values decrypt in PHP (round trip test through `php artisan tinker --execute`).
- **Verify:** `cargo test -p dlabs-crypt`

### P1.4 HTTP foundations
- **Status:** done
- **Depends on:** P0.4, P1.2
- **Read:** [00-current-state](00-current-state.md#contracts-the-new-system-must-keep), `app/Http/Middleware/VerifyBrowserOrigin.php`, `app/Support/ApiMessage.php`
- **Do:** `ApiError` → `ApiMessage` JSON; Laravel-style `422` validation error body; origin guard with identical rules and keys; locale negotiation; request id + tracing; body limit; route registration helper that also records the route in the ownership table.
- **Acceptance:** contract cases for the origin guard (same-origin, cross-site rejected, missing marker) pass on both targets.
- **Verify:** `cargo run -p dlabs-contract -- --target rust tests/contract/kernel/origin-guard`

### P1.5 i18n
- **Status:** done
- **Depends on:** P0.1
- **Read:** `docs/00-reference/50-workspace/90-i18n.md`
- **Do:** `dlabs-i18n`: load backend catalogs; `xtask i18n-export` converts `lang/{locale}/*.php` and package `lang/` to JSON (PHP stays authoritative until cutover, then the JSON becomes the source); `translate(key, params, locale)` with Laravel `:param` replacement and fallback locale; `ns::key` package namespaces.
- **Acceptance:** every key used by ported kernel modules resolves in `en` and `id`; a test fails on a missing key.
- **Verify:** `cargo test -p dlabs-i18n`

### P1.6 Desktop shell route and boot payload
- **Status:** done
- **Depends on:** P1.4, P1.5
- **Read:** `resources/views/workspace/index.blade.php`, `app/Http/Controllers/Workspace/DesktopController.php`, `docs/00-reference/50-workspace/00-desktop-kernel.md`
- **Do:** serve `/` from Rust: HTML equal to the Blade output (asset tags from the Vite manifest, `window.__DLABS_BOOT__` with identical keys and values), static `public/build` assets with immutable caching for hashed files, `/storage/*` public files.
- **Acceptance:** HTML diff against Laravel's output is empty apart from whitespace and the CSRF meta if unused; module `kernel-shell` switches to `rust` after shadow.
- **Verify:** contract case for `/`; browser checklist from P0.5.

### P1.7 Kernel preferences API
- **Status:** done
- **Depends on:** P1.4
- **Read:** `routes/desktop.php` and the controllers it names
- **Do:** port `desktop-preferences`, `window-layout`, `widget-layout`, `sidebar-widths`, `dock-order`, `desktop-icons`, `themes`, `greeting`, `unsplash`, `onboarding`, `metrics` routes (one module each in `ownership.toml`), following the cutover procedure. Broadcast calls (window layout) go through a temporary bridge that publishes to Reverb's HTTP API until P1.10.
- **Acceptance:** coverage gate passes per module; each module in `rust` state after shadow.
- **Verify:** `dlabs-contract --target laravel` and `--target rust` for each module.

### P1.8 Lock and PIN
- **Status:** done
- **Depends on:** P1.3, P1.4
- **Do:** port `api/lock/*` and `LockService` (bcrypt PIN, idle minutes, PIN length).
- **Acceptance / Verify:** as P1.7; existing PIN still unlocks after switching.

### P1.9 Workspace and tasks API
- **Status:** done
- **Depends on:** P1.7
- **Do:** port `api/workspace/*` (activities, artifacts, system, workflows) and `api/tasks/*`, including their services under `app/Services/Workspace` and `app/Services/Workflow`.
- **Acceptance / Verify:** as P1.7.

### P1.10 Realtime server (Reverb replacement)
- **Status:** done
- **Depends on:** P1.4
- **Read:** [10-target-architecture](10-target-architecture.md#realtime-replaces-reverb)
- **Do:** `dlabs-realtime`: Pusher protocol 7 subset used by `pusher-js` (connection established, subscribe/unsubscribe public/private, ping/pong, server events, error codes), `/broadcasting/auth` signature, and an HTTP publish API compatible with Reverb's so legacy Laravel can broadcast through it (`BROADCAST_CONNECTION=reverb` pointing at the Rust port). Then stop the Reverb sidecar.
- **Acceptance:** window layout sync between two tabs works with Laravel publishing and with Rust publishing; reconnect after core restart works.
- **Verify:** `cargo test -p dlabs-realtime`; two-tab browser check.

### P1.11 Event bus, job queue, scheduler
- **Status:** done
- **Depends on:** P1.1
- **Read:** [10-target-architecture](10-target-architecture.md#background-work)
- **Do:** `dlabs-events` (typed publish/subscribe), `dlabs-jobs` (durable SQLite queue in its own table `core_jobs`, retries, backoff, unique keys, visibility timeout), scheduler (5-field cron with the Vixie OR rule, intervals, overlap policy). Admin view: `GET /_core/jobs` JSON for debugging.
- **Acceptance:** crash during a job → job retried after restart; cron parser tested against the cases in `daemons/drunner`.
- **Verify:** `cargo test -p dlabs-events -p dlabs-jobs`

### P1.12 Package registry API
- **Status:** done
- **Depends on:** P1.4
- **Do:** port `GET /api/plugins`, widget list routes, `PluginChanged` handling, and the manifest reader (all fields in [00-current-state](00-current-state.md#contracts-the-new-system-must-keep)), still pointing at `plugins/` and `widgets/` folders. Install/uninstall stays legacy until P3.8.
- **Acceptance / Verify:** as P1.7.

## P2 - In-process runtime services

### P2.1 P2P kernel as a library
- **Status:** done
- **Depends on:** P0.1
- **Read:** `docs/00-reference/50-workspace/70-p2p/README.md`, `daemons/p2p/src/main.rs`
- **Do:** move `daemons/p2p` into `crates/dlabs-p2p` (lib + thin `p2pd` bin), expose `P2pNode::start(config) -> handle` and a Rust API for mailbox, doc, feed, blobs, contacts, signal; keep its HTTP/SSE API on its port unchanged; update the manifest build command and the Docker harness paths; run it inside `dlabs-core` when the runner no longer starts `p2pd`.
- **Acceptance:** existing p2p tests pass; the Docker four-peer harness passes with the moved binary; the desktop app shows peers online without the external daemon.
- **Verify:** `cargo test -p dlabs-p2p`; harness per `docs/00-reference/70-docker-test-harness.md`.

### P2.2 Mailbox bridge
- **Status:** done
- **Depends on:** P2.1, P1.11
- **Do:** mailbox kinds declare an owner (`legacy` or `rust`) in `ownership.toml`; Rust-owned kinds are delivered on the event bus; legacy-owned kinds keep flowing through `p2p:listen` until their module is cut over.
- **Acceptance:** a message kind switched to `rust` is never delivered twice or lost (test with the harness).
- **Verify:** `cargo test -p dlabs-legacy -p dlabs-p2p -p dlabs-core`

### P2.3 Metrics service
- **Status:** done
- **Depends on:** P0.3
- **Read:** the Metrics widget daemon source and README
- **Do:** `dlabs-metrics` with `sysinfo`, same SSE endpoint, payload, sampling interval, and SQLite ring buffer; history import from the old metrics database.
- **Acceptance:** the Metrics widget works unchanged against the Rust service; values match the Go daemon within sampling noise.
- **Verify:** `cargo test -p dlabs-metrics -p dlabs-core`

### P2.4 PTY service
- **Status:** done
- **Depends on:** P0.3
- **Read:** the DCode terminal daemon source and README
- **Do:** `dlabs-pty` with `portable-pty` (ConPTY on Windows), same WebSocket path, query parameters, message framing, resize, origin allowlist, and optional tmux attach.
- **Acceptance:** DCode terminal works unchanged (typing, resize, colors, `vim`, reconnect) on macOS and Windows.
- **Verify:** `cargo test -p dlabs-pty -p dlabs-core`

### P2.5 Full supervisor (drunnerd replacement)
- **Status:** done
- **Depends on:** P0.3, P1.11
- **Read:** `docs/00-reference/35-process-runner.md`, `docs/00-reference/50-workspace/21-package-daemons.md`
- **Do:** manifest discovery and rescan, every daemon field (`build cwd env health name port program ready requires runtime schedule stop_timeout type windows`), schedules through the scheduler, the runner HTTP API on its port (same routes the core and UI call), `runner:status` equivalent. Stop launching `drunnerd`.
- **Acceptance:** every unit that `drunnerd` runs today runs under the Rust supervisor with the same health; `runner:status` output equivalent.
- **Verify:** `cargo test -p dlabs-supervisor -p dlabs-core`

### P2.6 Agent runtime
- **Status:** done
- **Depends on:** P0.3, P2.5
- **Read:** [70-decisions-and-risks](70-decisions-and-risks.md) D9, the AiChat widget and DCode docs on their agent daemons
- **Do:** spike first: from the desktop app process, run `claude -p --output-format stream-json --input-format stream-json` with an MCP config for `/mcp/dlabs`, resume a session, cancel a turn, and confirm Keychain login works when spawned from the app. Record results in `docs/20-research/`. Then build `dlabs-agent` as a core service exposing sessions, streaming events, tool permission callbacks, and cancellation, with a fallback driver on the Anthropic Messages API (key from KeyVault).
- **Acceptance:** spike doc approved; a test session streams tokens and a tool call through the MCP server.

## P3 - Plugin runtime

### P3.1 Extension points and WIT v1
- **Status:** done
- **Depends on:** P1.12
- **Read:** [20-plugin-runtime](20-plugin-runtime.md)
- **Do:** generate the full list of core contracts and registries packages use (`rg 'use App\\(Contracts|Support|AgentMesh|Licensing|Commerce|Services|Events|Mcp)\\' plugins widgets`), map each to a WIT interface or a host capability, and write `wit/dlabsos-plugin/*.wit`. Mark which core services a package touches so P3.3-P3.5 cover them all.
- **Acceptance:** every used core symbol is mapped (table in the PR); `wasm-tools component wit wit/dlabsos-plugin` validates.

### P3.2 Plugin host core
- **Status:** done
- **Depends on:** P3.1
- **Do:** `dlabs-plugin-host`: engine config (pooling allocator, epoch interruption), compile cache, `InstancePre` per package, axum dispatch of `/api/plugins/{slug}/*` into `wasi:http/incoming-handler` with streaming bodies, limits, trap → `ApiMessage`, per-package logs and metrics.
- **Acceptance:** a test guest answers JSON and SSE; a trapping guest returns `500 plugin.guest_failed` without affecting other requests; 200 concurrent requests to one guest succeed.

### P3.3 Capabilities batch 1
- **Status:** done
- **Depends on:** P3.2, P1.3, P1.5
- **Do:** `db` (package database, SQL migrations, transactions), `kv` (with TTL, replaces `Cache::` use), `settings`, `log`, `i18n`, `files` (scopes and owner-granted paths), `secrets` (Laravel-format encrypt/decrypt with the node key). Permission checks on every call.
- **Acceptance:** each capability has host tests and a guest test through the SDK harness; denied permission returns `permission-denied` naming the permission.

### P3.4 Capabilities batch 2
- **Status:** done
- **Depends on:** P3.3, P1.10, P1.11
- **Do:** `process` (program resolution equal to `BinaryFinder`, arg policy, streaming stdout/stderr, exit status, kill, timeout), `http-client` (allowlist), `realtime` (package channels), `bus` (publish, enqueue, schedules from manifest, subscriptions).
- **Acceptance:** a guest runs `git status` in a granted project dir and streams output to the UI through realtime.

### P3.5 Capabilities batch 3
- **Status:** done
- **Depends on:** P3.4, P2.1
- **Do:** `p2p` (on the in-process P2P API), `licensing` (status for the calling package, signed-struct verification, domain separation helpers), `core` (projects, tasks, agent mesh, orders; typed records), `packages` (extension calls between packages), `mcp` export registration, elevated-operation verbs (initial set for DWebEnv, designed with its maintainers).
- **Acceptance:** each interface has host tests; cross-package call between two test guests works and is denied without the permission.

### P3.6 Guest SDK and cargo subcommand
- **Status:** done
- **Depends on:** P3.3
- **Do:** `dlabs-plugin-sdk` (entry macro, router, extractors, `ApiError`, typed import wrappers, test harness) and `cargo dlabs new|build|test|pack`; a template package with one route, one migration, one MCP tool, one job.
- **Acceptance:** `cargo dlabs new demo && cargo dlabs test && cargo dlabs pack` produces a valid `.dlpkg` on macOS, Linux, Windows.

### P3.7 Prebuilt package frontends
- **Status:** done
- **Depends on:** P1.6
- **Read:** [20-plugin-runtime](20-plugin-runtime.md#frontend-bundles), `docs/00-reference/50-workspace/10-plugins.md`, `docs/00-reference/50-workspace/30-design-system.md`
- **Do:** kernel build emits shared modules (`svelte` runtime, `@dlabsos/ui`, `@dlabsos/shared`, `@dlabsos/kernel`, `@dlabsos/i18n`, `@lucide/svelte`) and an import map in the shell HTML; package Vite library config (shared preset in `resources/js/package-build/`) with those modules external and Tailwind `@reference` CSS; `pluginLoader.js`, `widgetLoader.js`, `cardRegistry.js`, and package catalogs load from `GET /api/plugins` URLs when the manifest has `frontend.dist`, else keep the current glob path. Kernel code: multi-pass review before commit.
- **Acceptance:** one existing package built as dist loads and behaves identically to the glob build (navigation, state, i18n, cards, styles); `npm run build` clean; `npm run test:js` no new failures.

### P3.8 Package installer
- **Status:** done
- **Depends on:** P3.2, P3.7, P1.12
- **Do:** `.dlpkg` reader, signature and hash verification (licensing release scheme), WIT and `compat` checks, permission consent dialog in the kernel UI (`ctx.ui.dialog`, strings through `t()`), atomic activation with previous-version rollback, uninstall with optional data removal, `PluginChanged` event. Port `plugin:install|uninstall|pack` and widget equivalents to `dlabs-server package ...`.
- **Acceptance:** install, upgrade with a new permission (consent shown), rollback, uninstall all work from the UI and CLI.

### P3.9 Pilot: DNote
- **Status:** done
- **Depends on:** P3.3, P3.6, P3.8
- **Read:** `plugins/DNote/README.md`, [50-porting-playbook](50-porting-playbook.md)
- **Do:** port DNote's backend to a guest in its own repo (branch `rust-port`), following the full cutover procedure including the data move and image files; log time spent per step.
- **Acceptance:** DNote in `rust` state on the dev node; parity suite green on both targets; Pest tests mapped.

### P3.10 Pilot: DContainer
- **Status:** done
- **Depends on:** P3.4, P3.9
- **Do:** same as P3.9 for DContainer (process capability with `docker`).

### P3.11 Pilot review and estimate update
- **Status:** done
- **Depends on:** P3.9, P3.10
- **Do:** write `docs/20-research/YYYYMMDD-wasm-pilot-review.md`: hours per kLOC, SDK friction, missing capabilities, performance (p50/p95 latency per route versus Laravel, memory); update estimates in [41-workplan-packages](41-workplan-packages.md) and adjust WIT before more packages start.

## P4 - Platform domains

### P4.1 Licensing
- **Status:** done
- **Depends on:** P1.3, P1.11, P2.1
- **Read:** `docs/00-reference/60-licensing/` (all), especially `40-invariants.md`
- **Do:** port `app/Licensing` to `dlabs-licensing` byte-for-byte: canonical encoding, signed structs, domain separation, trust chain, license chain, replication, verification, revocation. Test vectors from PHP for every signed structure; invariants become tests.
- **Acceptance:** Rust verifies every license and cert in the dev database exactly as PHP does; signatures produced by Rust verify in PHP.

### P4.2 KeyVault
- **Status:** done
- **Depends on:** P1.3
- **Read:** `docs/00-reference/60-licensing/11-key-protection.md`
- **Do:** port `app/KeyVault` with vectors; existing envelopes open with the same passphrase.

### P4.3 Commerce
- **Status:** done
- **Depends on:** P4.1
- **Do:** port `app/Commerce` (order records, buyer reply address) and its routes.

### P4.4 Agent Mesh
- **Status:** done
- **Depends on:** P2.2, P4.1
- **Read:** `docs/00-reference/50-workspace/70-p2p/70-agent-mesh.md`, `docs/10-planning/40-agent-mesh.md`
- **Do:** port `app/AgentMesh` in four sub-tasks recorded here when started: (a) registry, cards, capabilities, roster; (b) policy gates, threads, task inbox, refusal reasons; (c) presence, schedule sources, sweeper; (d) HTTP routes and MCP routes. Package-facing parts are exposed through the `core.agent-mesh` WIT interface.

### P4.5 MCP server
- **Status:** done
- **Depends on:** P1.4, P3.5
- **Read:** `docs/00-reference/50-workspace/50-mcp-tools.md`
- **Do:** `dlabs-mcp` on `rmcp`, `/mcp/dlabs` with bearer auth, the 25 core tools ported with identical names and schemas, package tools from guests, guardrails and session invalidation on `PluginChanged`.
- **Acceptance:** `tools/list` snapshot identical to Laravel's for core tools; AI Chat works against the Rust endpoint.

### P4.6 Remaining core services
- **Status:** done
- **Depends on:** P4.4
- **Do:** port what is left under `app/Services` (P2P service, pairing, task handover, project database service, AI config and one-shot, workflow, system) and `app/Support` utilities still used; each route group as its own module.

### P4.7 Core commands
- **Status:** done
- **Depends on:** P4.6
- **Do:** classify the 32 core artisan commands into: runtime task (becomes a scheduled job or startup step), operator command (becomes `dlabs-server <subcommand>`), developer command (becomes `cargo xtask` or `cargo dlabs`), obsolete (deleted at P7). Port each.
- **Classification & Porting Matrix:**

| Command | Classification | Target Implementation |
|---|---|---|
| `env:init` | Operator Command | `dlabs-server env init` |
| `daemon:sync` | Operator Command | `dlabs-server daemon sync` |
| `daemon:build` | Operator Command | `dlabs-server daemon build` |
| `runner:status` | Operator Command | `dlabs-server runner status` |
| `runner:install` | Operator Command | `dlabs-server runner install` |
| `license:root-policy:seed` | Operator Command | `dlabs-server license root-policy:seed` |
| `license:gate-check` | Operator Command / Runtime | `dlabs-server license gate-check` |
| `p2p:listen-reload` | Operator Command | `dlabs-server p2p listen-reload` / `reload` |
| `p2p:mailbox-compact` | Operator Command / Runtime | `dlabs-server p2p mailbox-compact` / `compact` |
| `update:check` | Operator Command | `dlabs-server update check` |
| `update:apply` | Operator Command | `dlabs-server update apply` |
| `update:rebuild` | Operator Command | `dlabs-server update rebuild` |
| `provision:sync` | Operator Command | `dlabs-server provision sync` |
| `plugin:install` | Operator / Package CLI | `dlabs-server package install` / `cargo dlabs install` |
| `plugin:uninstall` | Operator / Package CLI | `dlabs-server package uninstall` / `cargo dlabs uninstall` |
| `plugin:pack` | Developer Command | `dlabs-server package pack` / `cargo dlabs pack` |
| `widget:install` | Operator / Package CLI | `dlabs-server package install` / `cargo dlabs install` |
| `widget:uninstall` | Operator / Package CLI | `dlabs-server package uninstall` / `cargo dlabs uninstall` |
| `widget:pack` | Developer Command | `dlabs-server package pack` / `cargo dlabs pack` |
| `core:bundle` | Developer Command | `cargo xtask core-bundle` |
| `core:bundle-inspect` | Developer Command | `cargo xtask core-bundle-inspect` |
| `core:bundle-sign` | Developer Command | `cargo xtask core-bundle-sign` |
| `core:bundle-verify` | Developer Command | `cargo xtask core-bundle-verify` |
| `package:prune-noncore` | Developer Command | `cargo xtask prune-noncore` |
| `theme:install` | Developer / Package CLI | `cargo xtask theme-install` |
| `theme:pack` | Developer Command | `cargo xtask theme-pack` |
| `theme:uninstall` | Developer / Package CLI | `cargo xtask theme-uninstall` |
| `p2p:listen` | Runtime Task | In-process P2P event loop in `dlabs-core` / `dlabs-server` |
| `p2p:blob-pins:sync` | Runtime Task | Scheduled job in `dlabs-jobs` |
| `license:catch-up` | Runtime Task | Scheduled sync task in `dlabs-licensing` |
| `inspire` | Obsolete | Laravel demo command, discarded at P7 |
| `app/Console/Commands/Concerns/*` | Internal trait | Absorbed into Rust command helper modules |
