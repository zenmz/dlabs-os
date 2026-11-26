# Workplan: upstream parity and stub removal (U0-U9)

Open work left after syncing the Rust port with upstream Laravel (`ori/upstream`) and removing faked handlers. Read this before taking any `U` task; task fields and the definition of done are the same as in [40-workplan-platform](40-workplan-platform.md) and [README](README.md#how-an-agent-executes-this-plan).

## Context for the executing agent

- **Branch:** `parity`. Upstream Laravel behavior is the source of truth: git ref `ori/upstream` (`684a272`), divergence base `824ae44`. Read upstream with `git show ori/upstream:<path>` and diff with `git diff 824ae44 ori/upstream -- <paths>`. A read-only Laravel checkout lives at `../core-ori/core`.
- **Mapping:** `app/Services`, `app/Listeners` → `crates/dlabs-core/src/services`, `crates/dlabs-http/src/*` (routes in `router.rs`); MCP tools → `crates/dlabs-mcp`; package PHP → `plugins/X/src` or `widgets/X/src` (WASM guest on `crates/dlabs-plugin-sdk`), package migrations → `plugins/X/server/migrations/NNNN_*.sql` (append, never edit an applied file); `lang/*.php` → `crates/dlabs-i18n/catalogs/{en,id}.json` or the package's own lang JSON.
- **Port, don't invent:** match upstream response shapes, status codes, and validation. Port the meaningful upstream tests (`tests/**`, `plugins/X/Tests`, `widgets/X/Tests`) as Rust tests. Never return hardcoded, simulated, or placeholder data: if something cannot work yet, fail honestly (error status or `unavailable`) and record it here.
- **Working tree:** about 530 uncommitted changes from parallel porting work, nothing committed yet (see U0.2). `plugins/DProject` and `plugins/DCode` are their own git repos with their own uncommitted and untracked files. Never `git stash`, `git reset`, `git checkout -- .` or `git clean`.
- **Disk is tight** (under 5 GB free). Use the shared `./target` with `CARGO_INCREMENTAL=0`. Build a package backend with `CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path <pkg>/Cargo.toml`, then copy `target/wasm-plugins/wasm32-wasip2/release/<crate>.wasm` to `<pkg>/server/backend.wasm`. Set `CARGO_TARGET_DIR` inline per command, never `export` it. Stale test binaries in `target/debug/deps` can be deleted when space runs out.
- **Status sources:** statuses below come from the reports of the agents that did the work and were not all re-run together. U0.1 re-verifies them.

## Priority order

| Order | Tasks | Why first |
|---|---|---|
| 1 | U0.1, U0.2 | A green, committed baseline before more changes pile up |
| 2 | U3.1, U4.1 | Interrupted work sitting in the tree untested |
| 3 | U2.1-U2.3, U1.4 | DMarket routes fail live without them |
| 4 | U1.1-U1.3, U1.5-U1.7, U3.2-U3.4, U4.2-U4.3 | Remaining parity gaps |
| 5 | U5.x, U6.x | Package-repo follow-ups and lower-risk gaps |
| 6 | U9.1, U9.2 | Release check and reference docs |

## U0 - Baseline

### U0.1 Green build and test baseline
- **Status:** todo
- **Depends on:** -
- **Do:** run the workspace checks and fix compile errors first. Known failures at the time of writing:
  - `dlabs-licensing` `cross_verification_test`: `test_bidirectional_signature_cross_verification_with_php` (line 212). Covered by U1.5.
  - `dlabs-http` `aichat_widget_test`: `test_agent_confirmations` (line 341). Covered by U4.2.
  - `dlabs-http` `dmarket_plugin_test`: 0/3, still asserts the old faked behavior. Covered by U2.2.
  - `dlabs-mcp` tool-count assertions were raised for the two new DSystem tools (`core_tools_parity_test`, `mcp_server_http_test`, `mcp_http_test`); confirm they pass.
  - Never run together: `cargo test -p dlabs-plugin-host`, `cargo test -p dlabs-p2p`.
- **Acceptance:** every failure is either fixed or listed in its owning `U` task with the exact test name.
- **Verify:** `cargo check -p dlabs-server -p dlabs-os --tests`; `cargo test --workspace --no-fail-fast`; each package's native `cargo test` (`plugins/*/Cargo.toml`, `widgets/*/Cargo.toml`).

### U0.2 Commit the working tree in reviewable groups
- **Status:** todo
- **Depends on:** U0.1
- **Do:** commit with explicit pathspecs (repo rule), one commit per group, English messages that explain what and why. Suggested groups: agent mesh (`crates/dlabs-agent-mesh`, `crates/dlabs-http/src/agent_mesh*.rs`); core stub removal (system health, supervisor wiring, AI config, greeting quip, core provider, updater, deleted in-memory services); licensing ingest and gate readiness (`crates/dlabs-licensing`, `apps/server/src/license_cli.rs`, `licensing_routes.rs`); plugin host capabilities and WIT (`wit/`, `crates/dlabs-plugin-sdk/wit/`, `crates/dlabs-plugin-host`, `package_admin.rs`); MCP DSystem tools and DSystem backend removal; one commit per built-in package (DChat, DMarket, DCalendar, AiChat). Commit DProject and DCode inside their own repos.
- **Acceptance:** `git status` in core shows only files deliberately left out, each named in the last commit body.
- **Verify:** `git log --stat` reviewed group by group.

## U1 - Core

### U1.1 Real `update` CLI
- **Status:** todo
- **Depends on:** U0.1
- **Do:** `dlabs-server update check|apply|rebuild` in `apps/server/src/update_cli.rs` still prints fixed results. Rebuild it on `dlabs_core::support::updater` (the same git updater the DSystem update routes in `crates/dlabs-http/src/packages/mod.rs` use). Upstream: `app/Console/Commands/UpdateApplyCommand.php` and siblings, `app/Support/Updater/`.
- **Acceptance:** `check` reports real ahead/behind per repo with upstream skip reasons; `apply` fast-forwards only.
- **Verify:** `cargo test -p dlabs-server --test core_commands_test` with new cases on a temporary git repo.

### U1.2 Desktop core updates through the Tauri updater
- **Status:** todo
- **Depends on:** U1.1
- **Do:** when core is not a git checkout (installed desktop app), the DSystem updates list has no "core" row and the registered Tauri updater plugin is never called. Report the Tauri updater status as the core row and apply through it. Read [80-updates](../../00-reference/80-updates.md) first.
- **Acceptance:** an installed build shows "core" with the real available version; apply downloads, verifies the signature, and restarts.
- **Verify:** manual test on a packaged build against a test release feed; note the result in the PR.

### U1.3 Daily license gate snapshot on desktop load
- **Status:** todo
- **Depends on:** U0.1
- **Do:** upstream records `GateReadiness::snapshotToday()` when the desktop page loads (`app/Http/Controllers/Workspace/DesktopController.php`). Call the ported `GateReadiness` snapshot (`crates/dlabs-licensing/src/runtime/gate_readiness.rs`) from the shell handler (`crates/dlabs-http/src/shell.rs`), at most once per day, never failing the page load.
- **Acceptance:** loading `/` twice in a day writes one snapshot.
- **Verify:** `cargo test -p dlabs-http` with a new shell test.

### U1.4 Forward P2P feed frames to packages
- **Status:** todo
- **Depends on:** U0.1
- **Do:** the host only dispatches `type: "mailbox"` frames to package `on-event`; `type: "feed"` frames (DMarket catalog feed) are dropped. Forward them in `crates/dlabs-http/src/plugin_runtime.rs` / `crates/dlabs-plugin-host/src/dispatch.rs` to packages whose manifest declares the feed, with the same permission checks as mailboxes. Upstream: `plugins/DMarket/Listeners/CatalogFeedIngestListener.php`.
- **Acceptance:** a signed catalog feed frame reaches DMarket's inbound handler and is ingested or quarantined.
- **Verify:** a test in `crates/dlabs-http/tests/dmarket_plugin_test.rs`.

### U1.5 Fix the licensing cross-verification test
- **Status:** todo
- **Depends on:** U0.1
- **Do:** find why `test_bidirectional_signature_cross_verification_with_php` fails (vectors, canonical JSON, or a changed domain-separation constant). Fix the code, not the vector, unless the upstream vector itself changed in `ori/upstream`.
- **Verify:** `cargo test -p dlabs-licensing --test cross_verification_test`.

### U1.6 Frontend build and browser check of changed UI
- **Status:** todo
- **Depends on:** U0.2
- **Do:** the Svelte changes were never built or opened: `resources/js/kernel/desktop/DaemonHealthDialog.svelte` (real supervisor data, no `php artisan` hints), DSystem `frontend/App.svelte` and lang files (rebuild-status polling removed), AiChat frontend. Run `pnpm build`, start the app, and check each surface in a browser: data, navigation, console errors, Indonesian and English strings.
- **Acceptance:** no console errors; daemon panel lists real units; DSystem install and uninstall refresh the list.
- **Verify:** `pnpm build`; `pnpm test` (no new failures); screenshots in the PR.

### U1.7 Frontend of packages installed at runtime
- **Status:** todo
- **Depends on:** U1.6
- **Do:** the Rust core has no `RebuildAssetsJob`. A package installed through DChat transfer or DMarket loads its backend but a frontend shipped as source needs a build before its window renders. Decide (record in [70-decisions-and-risks](70-decisions-and-risks.md)): require a prebuilt `frontend/dist` in every package archive (preferred, see P3.7), or run a build after install when npm is available. Implement the decision in the installer (`crates/dlabs-plugin-host/src/installer.rs`).
- **Acceptance:** a package installed from another node opens its window without a manual build.
- **Verify:** install a packed package through `POST /api/packages/install` and open it in a browser.

## U2 - DMarket

### U2.1 Manifest permissions
- **Status:** todo
- **Depends on:** U0.1
- **Do:** the rewritten guest needs permissions its `plugins/DMarket/manifest.json` does not grant yet: `licensing: true`, `bus: true`, `keyvault: ["buyer"]`, `manage_packages: true`, realtime channels `dmarket-orders` and `licenses`, P2P mailboxes `dmarket-order`, `dmarket-license`, `dmarket-catalog`. Check each against what `plugins/DMarket/src` actually calls; grant nothing extra.
- **Acceptance:** live DMarket routes no longer fail with permission or `license-store-unavailable` errors.
- **Verify:** U2.2.

### U2.2 Rewrite the DMarket HTTP test
- **Status:** todo
- **Depends on:** U2.1
- **Do:** `crates/dlabs-http/tests/dmarket_plugin_test.rs` still expects faked results (order status `requested`, inbound objects stored as `valid`) and gives the guest no license store, KeyVault storage, or permissions. Build the fixture on a core DB with `PackageLicenseResolver` (`licensing_routes.rs`), a temporary KeyVault storage dir holding a buyer key, and the new permissions. Port the cases from upstream `plugins/DMarket/Tests` (buyer controller, package controller, inbound, mailbox listeners).
- **Acceptance:** wrong passphrase returns 422, node without `enc_pubkey` returns 409, unverified catalog objects are quarantined, invalid ones return 422.
- **Verify:** `cargo test -p dlabs-http --test dmarket_plugin_test`; DMarket native `cargo test`.

### U2.3 Create the buyer key
- **Status:** todo
- **Depends on:** U2.1
- **Do:** nothing in Rust creates `licensing/keys/buyer.envelope.json`, so every order returns 422. Port the upstream KeyVault initialisation for the buyer role (find it with `git grep -n -i "buyer" ori/upstream -- app/KeyVault app/Console`) as a `dlabs-server` subcommand and, if upstream has one, the UI flow.
- **Acceptance:** after initialising, an order with the right passphrase is submitted.
- **Verify:** CLI test in `apps/server/tests/core_commands_test.rs`; manual order in the UI.

### U2.4 Remaining DMarket gaps
- **Status:** todo
- **Depends on:** U2.2
- **Do:** decide and record per item: seller-side accept, reject, and expire actions (upstream puts them in the publisher package, not DMarket); upstream DMarket console commands; registering pins in a pinned-blob registry (pins are currently set and released directly).

## U3 - DCalendar

### U3.1 Finish the interrupted DCalendar fixes
- **Status:** todo
- **Depends on:** U0.1
- **Do:** an earlier pass edited `plugins/DCalendar/src/lib.rs` and stopped before testing:
  - `PUT /events/:id` with scope `following` now returns 422 `unsupported_scope` (early return near line 574 and the match arm near line 630). Implement it as upstream `Support/EventWriter.php` does, using the existing `Recurrence::truncate` (line 187). Check that scope `all` applies every field (notes, location, all_day, dates, tzid, show_as, visibility).
  - `expand_event` (line 324) was changed so recurring occurrences keep their duration and timezone (upstream `Support/OccurrenceExpander.php`). Confirm with tests.
  - `GET /reminders/upcoming` (line 711) must compute from occurrences times reminder offsets, not from delivery rows (upstream `Support/ReminderScheduler.php`).
  - Keep the availability card and timezone logic added for the agent mesh (`src/availability.rs`, `Tests/availability_test.rs`).
- **Acceptance:** recurring busy blocks have real length; editing "this and following" splits the series; upcoming reminders appear without any prior claim.
- **Verify:** DCalendar native `cargo test` (`recurrence_parity_test`, `availability_test`, new tests); rebuild and copy `server/backend.wasm`.

### U3.2 Proposals
- **Status:** todo
- **Depends on:** U3.1
- **Do:** `GET /proposals` and `POST /proposals/:id/accept|reject` (lines 859-950) skip the sweep, `can_share`, conflict check, `share`, and roster membership, and never complete the requester's approval, so the sender never gets an answer. Port `Support/ProposalDecisions.php:52-130`; complete the approval through the core SDK endpoint `POST /api/sdk/v1/agent-mesh/complete`.
- **Verify:** DCalendar native tests plus a case in `crates/dlabs-http/tests/agent_mesh_test.rs`.

### U3.3 Shared projects list
- **Status:** todo
- **Depends on:** U0.1
- **Do:** the `core::get_projects` hostcall now returns mesh rosters with `id` = the project reference as JSON and `path` = the confirmed checkout. Update `list_projects` (line 693) to parse `id` into provider/uid as upstream `Support/SharedProjects.php` does.
- **Verify:** DCalendar native tests.

### U3.4 `dcalendar.propose_slot`
- **Status:** todo
- **Depends on:** U3.2
- **Do:** port the upstream agent-mesh capability that proposes meeting slots to a peer.

## U4 - AiChat

### U4.1 Finish the slash-command skill scan
- **Status:** todo
- **Depends on:** U0.1
- **Do:** `GET /api/ai-chat/commands` was rewritten (`widgets/AiChat/src/routes.rs` lines 52-118) to scan project, user, and plugin `.claude/skills` like upstream `Services/AiChatService.php:56-118`, but was never compiled or tested. Fix and test it. Then narrow the manifest: it now grants `files` read on the whole `home` scope; restrict it to what the scan needs. Plugin `installPath` values are absolute paths, so check they resolve inside the granted scope instead of silently returning nothing.
- **Acceptance:** project skills win over user and plugin skills with the same name; entries without `name` are skipped; nothing outside the granted roots is read.
- **Verify:** AiChat native `cargo test` with a new test; rebuild and copy `server/backend.wasm`.

### U4.2 Fix `test_agent_confirmations`
- **Status:** todo
- **Depends on:** U0.1
- **Do:** `crates/dlabs-http/tests/aichat_widget_test.rs` line 341 fails after the agent-mesh confirmation changes. Decide whether the test or the code is wrong by reading upstream `widgets/AiChat/Tests`.
- **Verify:** `cargo test -p dlabs-http --test aichat_widget_test`.

### U4.3 One AI config for core and AiChat
- **Status:** todo
- **Depends on:** U0.1
- **Do:** core now keeps the AI config in the persisted `ai` setting (loaded at startup, written by `PUT /api/ai/config`), as upstream does. AiChat still keeps its own `ai_chat_config` KV (`widgets/AiChat/src/settings.rs`), so its "enabled" toggle does not reach the kernel and the agent mesh may answer `unavailable`. Read with `settings::get("ai")` and write through `PUT /api/ai/config`; migrate existing `ai_chat_config` values once.
- **Acceptance:** toggling AI in AiChat changes `GET /api/ai/config`, and the value survives a restart.
- **Verify:** AiChat native tests and `aichat_widget_test`.

## U5 - DProject and DCode (own repos)

Work in `plugins/DProject` and `plugins/DCode` and commit there.

### U5.1 DProject schedule routes
- **Status:** todo
- **Depends on:** U0.2
- **Do:** the HTTP routes for S-curve, baseline, and schedule are still stubs; only the agent capability computes them (`src/schedule.rs`, `src/agent.rs`). Serve the routes from the same code. Also add the project-creator check for non-mirrored projects using the `p2p.identity` hostcall.
- **Verify:** DProject native tests including `Tests/agent_schedule_test.rs`.

### U5.2 DCode owner inbox and audit runner
- **Status:** todo
- **Depends on:** U0.2
- **Do:** owner routes `inbox_link` and `inbox_reject` are stubs (the owner can use the core task routes meanwhile). The audit runner was a Python daemon upstream and does not exist in Rust: `dcode.audit_repo` answers `unavailable` unless an `audit-runner.enabled` marker exists, and the runner `asks` endpoints are stubs because core has no listener for thread answers. Decide whether to port the runner into core or remove the capability from the card (record the decision), then implement it.
- **Verify:** DCode native tests.

### U5.3 Agent-mesh gaps for package capabilities
- **Status:** todo
- **Depends on:** U0.2
- **Do:** the core policy does not enforce upstream argument gates (audit item validation, activity date range); there is no `repo` mismatch check for audits; peer answers for `dproject.member_activity` and `dcode.activity` get only the scope text because the isolated model has no scoped data tool. Add the gates in `crates/dlabs-agent-mesh` and a scoped read tool for isolated sessions.
- **Verify:** `cargo test -p dlabs-agent-mesh`; `cargo test -p dlabs-http --test agent_mesh_test`.

## U6 - DChat follow-ups

### U6.1 Transfer hardening
- **Status:** todo
- **Depends on:** U0.2
- **Do:** add a unique-job guard for package installs (today duplicates are avoided only by state checks and node message dedupe); register pins in a pinned-blob registry; generate job failure reasons in the user's locale instead of English.
- **Verify:** DChat native tests; `cargo test -p dlabs-http --test dchat_plugin_test`.

## U9 - Release check

### U9.1 End-to-end check on two nodes
- **Status:** todo
- **Depends on:** all U tasks above that are not blocked
- **Do:** run the desktop app on two machines; check daemon panel, DSystem updates, DChat package transfer both directions, DMarket order flow, agent-mesh ask, task handover, and calendar availability between peers.
- **Verify:** written results in `docs/20-research/YYYYMMDD-parity-e2e.md`.

### U9.2 Reference docs
- **Status:** todo
- **Depends on:** U0.2
- **Do:** document what is now live: new WIT interfaces and permissions (`keyvault`, `licensing` hostcalls, `packages` admin with `manage_packages`, `p2p` frame and blob calls) in [20-plugin-runtime](20-plugin-runtime.md) and `docs/00-reference/50-workspace/`; runner and daemon CLI changes (`runner install` removed, supervisor in-process) in [35-process-runner](../../00-reference/35-process-runner.md); agent-mesh task handlers and SDK endpoints in [40-agent-mesh](../40-agent-mesh.md). Update the `docs/README.md` index for any new file.
- **Verify:** the broken-link check in [00-naming-convention](../../00-naming-convention.md#other-rules).
