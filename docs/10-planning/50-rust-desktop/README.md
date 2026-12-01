# Rust desktop: rewrite plan and execution guide

Plan to turn DLabsOS into a native desktop application whose backend, daemons, and plugin backends are all Rust, while the Svelte UI is reused. Written to be executed task by task by a coding agent; read this file first, then the docs in the order below.

## Goal

- One installable desktop app per OS (macOS, Windows; Linux best-effort), built with Tauri 2.
- Every server-side line is Rust: the core (today Laravel in `app/`), all package backends (today PHP in each package), and every daemon (today Go and Python; `p2pd` is already Rust).
- The Svelte desktop kernel and package frontends keep working with no user-visible regression.
- Existing installs upgrade without losing data: the SQLite database, P2P identity, KeyVault/DVault keys, and package data are imported.
- A headless server binary built from the same crates replaces the current Docker image and native bundle for VPS nodes.

## Non-goals

- Rewriting the UI in a Rust UI framework (Dioxus, Slint, egui). The UI stays Svelte in the system webview.
- Changing product behavior while porting. A port is a port; feature work waits or happens after the module's cutover.
- Rewriting third-party tools that DLabsOS supervises (code-server, git, docker, nginx). They stay external programs.

## Reading order

| Doc | Read when |
|---|---|
| [00-current-state](00-current-state.md) | Before anything: what exists today, sizes, contracts that must survive, data to migrate |
| [10-target-architecture](10-target-architecture.md) | Before writing Rust: crate layout, process model, HTTP server, storage, realtime, MCP, server mode |
| [20-plugin-runtime](20-plugin-runtime.md) | Before touching packages: WASM component plugins, WIT, permissions, frontend loading, packaging |
| [30-migration-strategy](30-migration-strategy.md) | Before porting any route: strangler proxy, table ownership, data import, parity tests, cutover |
| [40-workplan-platform](40-workplan-platform.md) | Phases P0-P4: shell, core, services, plugin runtime, platform domains |
| [41-workplan-packages](41-workplan-packages.md) | Phases P5-P7: package ports, Python/Go removal, final cutover |
| [45-workplan-upstream-parity](45-workplan-upstream-parity.md) | Tasks U0-U10: open upstream-parity gaps, interrupted work, and stub removal after the 1.0 port |
| [46-upstream-sync](46-upstream-sync/README.md) | Tasks S0-S9: port upstream Laravel `684a272..e3b808c` and the newest DCode, DSpec, DProject, DVault upstream commits |
| [47-plugin-ports](47-plugin-ports/README.md) | Tasks P0-P2: port the remaining plugin repos to Rust (ports are never bundled); [30-php-exit-roadmap](47-plugin-ports/30-php-exit-roadmap.md) orders every remaining PHP-to-Rust task into waves with an exit check |
| [48-parity-sync](48-parity-sync/README.md) | Tasks R0-R6: bring DCode, DProject, DNote, DSpec and the packages built into core to byte-equal frontends and honest backends against upstream `5489788d` and the plugin heads of 2026-12-01; parity script as the acceptance check |
| [50-porting-playbook](50-porting-playbook.md) | Every time you port a module: step-by-step recipe and Laravel-to-Rust mapping |
| [60-engineering-rules](60-engineering-rules.md) | Always: Rust conventions, testing, commits, safety rules on this machine |
| [70-decisions-and-risks](70-decisions-and-risks.md) | When a choice is unclear: adopted decisions, rejected alternatives, open questions, risks |

## How an agent executes this plan

1. **Pick a task.** Tasks live in the two workplan docs with IDs like `P2.3`. Take the lowest-numbered task whose status is `todo` and whose `Depends on` tasks are all `done`. Do one task at a time.
2. **Read its context.** Every task links the sections it needs. Read them and the code it names before editing. The code is the source of truth; if a doc here disagrees with the code, trust the code and fix the doc in the same commit.
3. **Work on a branch** named `rust/<task-id>-<short-slug>` (for example `rust/p1-4-origin-guard`). Never commit straight to `main`.
4. **Meet the acceptance criteria** listed in the task, run every command in its `Verify` line, and paste the results in the commit body or PR description. A task is not done because the code compiles.
5. **Update the task status** (`todo` → `done`) in the workplan in the same commit that completes it. If a task turns out wrong or too big, split or rewrite it in the workplan rather than silently doing something else.
6. **Record knowledge where it belongs.** A spike or measurement goes into `docs/20-research/YYYYMMDD-topic.md`. A decision that changes this plan goes into [70-decisions-and-risks](70-decisions-and-risks.md). Once a part of the new system is live, its behavior is documented in `docs/00-reference/` (repo rule: code and its reference doc change together).
7. **When blocked** (missing credential, unclear owner decision, failing upstream), stop, write a handover in `.dlabs/handovers/YYYYMMDD-NN-topic.md` (see `docs/00-naming-convention.md`), set the task status to `blocked: <reason>`, and pick another unblocked task.

### Definition of done (every task)

- Acceptance criteria met and verified by the commands listed in the task.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass.
- Any PHP behavior the task replaces is covered by a contract test that passes against both backends (see [30-migration-strategy](30-migration-strategy.md#parity-contract-tests)).
- No regression in what still runs on Laravel: `composer test:core` (and the touched package's tests) still pass.
- If the UI is affected: `npm run build` is clean, `npm run test:js` shows no new failures, and the function was checked in a browser or the desktop window (navigation, state, data, console errors).
- Docs updated: the workplan status, plus `00-reference/` for anything now live.
- Committed with explicit pathspecs and an English message that explains what and why.

## Effort

About **40-50 person-months** in total: roughly 12-16 months for a team of 3-4 Rust engineers. Platform phases P0-P4 take 12-17 person-months and package ports P5 about 26-32 (assumed 1 person-month per 2,500 lines of package PHP, tests and cutover included); P6-P7 add 2-3. Per-phase figures are in the workplans. The range narrows after the P3 pilots measure real porting speed (task P3.11).

## Glossary

| Term | Meaning here |
|---|---|
| Core | Everything every node needs: kernel API, settings, licensing, KeyVault, commerce, agent mesh, MCP, runtime services |
| Package | A plugin or widget with its own repo (`plugins/{Name}`, `widgets/{Name}`), or a built-in one marked `"protected": true` |
| Legacy backend | The current Laravel app, run as a sidecar process during the migration |
| Strangler proxy | The Rust HTTP server forwarding every route it does not yet own to the legacy backend |
| Host | The Rust core when it runs package backends compiled to WebAssembly |
| Guest | A package backend compiled to a WebAssembly component |
| Capability | A host function a guest may call only if its manifest declares the matching permission |
| Cutover | The moment a module's routes, jobs, and tables move from the legacy backend to Rust for good |
