# Workplan: upstream parity and stub removal (U0-U10)

Open work left after syncing the Rust port with upstream Laravel (`ori/upstream`) and removing faked handlers. Read this before taking any `U` task; task fields and the definition of done are the same as in [40-workplan-platform](40-workplan-platform.md) and [README](README.md#how-an-agent-executes-this-plan).

## Context for the executing agent

- **Branch:** `parity`. Upstream Laravel behavior is the source of truth: git ref `ori/upstream` (`684a272`), divergence base `824ae44`. Read upstream with `git show ori/upstream:<path>` and diff with `git diff 824ae44 ori/upstream -- <paths>`. A read-only Laravel checkout lives at `../core-ori/core`.
- **Mapping:** `app/Services`, `app/Listeners` → `crates/dlabs-core/src/services`, `crates/dlabs-http/src/*` (routes in `router.rs`); MCP tools → `crates/dlabs-mcp`; package PHP → `plugins/X/src` or `widgets/X/src` (WASM guest on `crates/dlabs-plugin-sdk`), package migrations → `plugins/X/server/migrations/NNNN_*.sql` (append, never edit an applied file); `lang/*.php` → `crates/dlabs-i18n/catalogs/{en,id}.json` or the package's own lang JSON.
- **Port, don't invent:** match upstream response shapes, status codes, and validation. Port the meaningful upstream tests (`tests/**`, `plugins/X/Tests`, `widgets/X/Tests`) as Rust tests that call the real code. Never return hardcoded, simulated, or placeholder data: if something cannot work yet, fail honestly (error status or `unavailable`) and record it here.
- **Tests:** a test that fails is fixed in the code unless upstream proves the test wrong; cite the upstream test in the commit body when an expected value changes. A test that copies the logic it checks, or only exercises a library, does not count.
- **Repos:** `plugins/DProject` and `plugins/DCode` are their own git repos; commit there. Never `git stash`, `git reset`, `git checkout -- .` or `git clean`.
- **Disk is tight.** Use the shared `./target` with `CARGO_INCREMENTAL=0`; `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0` keeps a full workspace test build near 6 GB. Build a package backend with `CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path <pkg>/Cargo.toml`, then copy `target/wasm-plugins/wasm32-wasip2/release/<crate>.wasm` to `<pkg>/server/backend.wasm`. Set `CARGO_TARGET_DIR` inline per command, never `export` it.
- **Status discipline:** set a task to `done` in the same commit that completes it, and write the why in the commit body. A task stays `todo` while any **Remaining** item is open.

## Verified state

Checked against the code on `parity` at `ef1efbb` (DProject `026607b`, DCode `21d4849`): after `cargo clean`, `cargo test --workspace --no-fail-fast` passes, and the package suites pass (`DCalendar`, `AiChat`, `DChat`, `DMarket`, `DProject`, `DCode` native `cargo test`). Passing suites do not mean a task is done: the **Remaining** items below come from reading each change against its task and upstream. Two-machine checks have not been run ([parity E2E snapshot](../../20-research/20261126-parity-e2e.md)).

## Priority order

| Order | Tasks | Why first |
|---|---|---|
| 1 | U10.1-U10.5 | Security or data-loss defects in shipped code |
| 2 | U1.5, U4.2 | Tests that pass for the wrong reason |
| 3 | U3.1, U3.2, U1.2, U1.7 | User-visible wrong behavior |
| 4 | Remaining items of U1.1, U1.4, U2.x, U3.4, U4.1, U4.3, U5.1, U6.1, U10.6-U10.10 | Parity gaps |
| 5 | U9.1, U9.2 | Release check and docs |

## U0 - Baseline

### U0.1 Green build and test baseline
- **Status:** done

### U0.2 Commit the working tree in reviewable groups
- **Status:** done
- **Note:** the grouping commits have empty bodies; later commits must explain why. `e8305ac` vendors `crates/dlabs-p2p/vendor/netdev` (about 14k lines); record the reason in [70-decisions-and-risks](70-decisions-and-risks.md).

## U1 - Core

### U1.1 Real `update` CLI
- **Status:** todo
- **Done:** `apps/server/src/update_cli.rs` runs the real `Updater`, matches upstream output, honours the auto switch for `--terjadwal`, and tests fast-forward on a temporary repo.
- **Remaining:**
  - Core detection treats the current directory as core whenever it has `.git` (`update_cli.rs:75`): run from `plugins/DProject` it fast-forwards that repo and runs `pnpm build` there. Resolve core from config like the other CLI commands.
  - Package repos come from `config.package_roots()` without `adopt_package_workspace_root()` (`:86`), so DProject and DCode are skipped.
  - `run_rebuild` (`:195-208`) only runs `pnpm build` and migrations and silently skips migrations when the DB is unreachable; upstream also syncs daemons and reloads. Database errors in the `--terjadwal` auto check (`:125-137`) are swallowed and assume "auto on".
  - No scheduled unit calls `update apply --terjadwal`.
  - Tests for skip reasons and package repos.
- **Verify:** `cargo test -p dlabs-server --test core_commands_test`.

### U1.2 Desktop core updates through the Tauri updater
- **Status:** todo
- **Done:** `DesktopUpdater` trait, Tauri implementation (`apps/desktop/src/main.rs:479-507`), "core" row.
- **Remaining:**
  - Apply restarts the app (`main.rs:504`) before the HTTP response is sent and before the last-run record is saved (`crates/dlabs-http/src/packages/mod.rs:630-645`). Answer first, save the record, then restart (for example a short delayed restart task). The mock in the test returns normally, so the test cannot catch this: make the test assert the order of response and restart.
  - An updater `check()` error during apply is dropped (`packages/mod.rs:630`).
  - With no git checkout and no desktop updater (headless bundle), `dsystem_updates` still adds a "core" row (`:546`) and `/updates/core` answers `state: "current"` (`:698`) without checking. Report `unavailable`.
  - Manual test on a packaged build against a test release feed, recorded in the E2E doc.
  - Document the desktop updater in [80-updates](../../00-reference/80-updates.md).

### U1.3 Daily license gate snapshot on desktop load
- **Status:** done

### U1.4 Forward P2P feed frames to packages
- **Status:** todo
- **Done:** feed frames are dispatched to packages (`plugin_runtime.rs:250-331`, `dispatch.rs:81-83`).
- **Remaining:**
  - Nothing subscribes to the catalog feed (no `feed_subscribe` caller, no port of upstream `catalog:catch-up`), so on a fresh node live catalog frames never arrive.
  - A failed feed dispatch is neither acked nor retried, and `drain()` replays only mailbox inboxes (`plugin_runtime.rs:271-293`, `:315-331`).
  - Declaring a feed also grants the mailbox of the same app (`plugin_runtime.rs:455-464`, `installer.rs:540-548`); keep the two grants separate.
  - The test calls `manager.dispatch_p2p_frame` directly (`dmarket_plugin_test.rs:527`); add one through the live `P2pInbound` path.

### U1.5 Fix the licensing cross-verification test
- **Status:** todo
- **Remaining:** `crates/dlabs-licensing/tests/cross_verification_test.rs:198` runs `php -r "require '/Users/zen/Dlabs/DApps/core/vendor/autoload.php'…"` and needs `App\Licensing\Canonical`. It passes on the development node only because of an untracked local symlink `app -> ../core-ori/core/app`. PHP is gone from the product: replace the live PHP call with recorded vectors in `fixtures/` (generate them once from `../core-ori/core`, commit the generator command in the test's doc comment) so the test runs on any machine and in CI. Then remove the symlink.
- **Verify:** the test passes with the symlink removed.

### U1.6 Frontend build and browser check of changed UI
- **Status:** todo
- **Remaining:** the E2E snapshot reports a single-node headless check but has no screenshots. Attach screenshots of the daemon panel (EN and ID) and DSystem install and uninstall to the E2E doc.

### U1.7 Frontend of packages installed at runtime
- **Status:** todo
- **Done:** decision D14 (prebuilt `frontend/dist` required); `validate_prebuilt_frontend` on open and pack (`installer.rs:440`, `:943`); `bundle_url` and registry reload for plugins.
- **Remaining:**
  - Widgets installed at runtime never appear: `resources/js/kernel/desktop/widgetLoader.js` reads only build-time manifests (`import.meta.glob`, lines 5-8). Load widget manifests from the server as `pluginLoader.js` does for plugins.
  - No package except DNote and DContainer has a `frontend/dist`, so `dlabs-server package pack` and DChat package export (`plugins/DChat/src/host.rs:105`) fail for every built-in plus DProject and DCode. Add a build step that produces `frontend/dist` for a package (in `cargo dlabs pack` or `xtask`), and use it for every package that can be shared.
  - The automatic `bundle_url` sends DContainer to a stale `frontend/dist/main.js`; rebuild or remove stale dist output.
  - Cross-node install of a real package (part of U9.1).

## U2 - DMarket

### U2.1 Manifest permissions
- **Status:** todo
- **Done:** every new grant is used.
- **Remaining:** remove unused grants from `plugins/DMarket/manifest.json`: `kv` (no `kv::` calls), `files` data/storage (no file calls), and narrow `settings: ["*"]` to `dmarket_mirror_enabled` (`delivery.rs:106`).

### U2.2 Rewrite the DMarket HTTP test
- **Status:** todo
- **Done:** wrong passphrase 422, missing `enc_pubkey` 409, quarantine, invalid 422.
- **Remaining:**
  - Fixtures insert rows as `verify_status='valid'` with fake signatures (`dmarket_plugin_test.rs:217`, `:235`, `:586`) and accept orders by direct SQL (`:314`). Build signed objects with the licensing test keys and go through the real ingest and order flow.
  - Permissions are built by hand (`:106`); parse them from `plugins/DMarket/manifest.json` so the test also checks U2.1.
  - Restore the dropped assertions (verified catalog, license list contents, install of a verified package) and port the missing upstream cases: second submit within the window returns the same order; unknown offer 422; licenses with revoked entries, `freshness`, `gate_readiness`; install with missing bytes 409, withdrawn release rejected, unknown release 404, approved order queues the byte pull; mailbox listener ignores other frame types and apps and skips duplicates.
  - The comment at `:426` says 202 while the test asserts 200.

### U2.3 Create the buyer key
- **Status:** todo
- **Done:** `dlabs-server key issue` (`apps/server/src/key_cli.rs`), ported from the older `KeyIssueCommand.php` (`b6ac1a2`); current upstream has none.
- **Remaining:** see U10.3 for the `--force` defect. Also: messages are Indonesian (English only, translate through `dlabs-i18n` if user-facing) and the test asserts the Indonesian text; no repeat-passphrase check; `--passphrase` exposes the secret on the command line (prefer stdin without echo); a config error falls back to a relative `storage` path (`:111-114`); unknown arguments are ignored (`:104`); `--network` can create an envelope the runtime cannot unlock. Add a test that issues a key with the CLI and then places an order.

### U2.4 Remaining DMarket gaps
- **Status:** todo
- **Remaining:** record in [70-decisions-and-risks](70-decisions-and-risks.md) the decisions on seller-side accept, reject, and expire; the upstream DMarket console commands (`catalog:catch-up`, see U1.4); and pin registration (U10.4).

## U3 - DCalendar

### U3.1 Finish the interrupted DCalendar fixes
- **Status:** todo
- **Done:** "this and following" splits the series (`plugins/DCalendar/src/lib.rs:797`), scope `all` writes every field, occurrences keep their duration.
- **Remaining:**
  - Recurring all-day reminders never fire after the first occurrence: every expanded occurrence carries the series' first `start_date`, and `occurrence_key` / `start_of_occurrence` use it (`lib.rs:396`, `:994-1010`). Use each occurrence's own date, as upstream `ReminderScheduler` does.
  - Expansion runs in UTC (`DTSTART…Z`, `lib.rs:360`, `:621`) instead of the event's timezone as in upstream `OccurrenceExpander::rule()`; times drift across DST and weekday rules are wrong outside UTC. `count_occurrences_before` repeats this.
  - A "following" edit accepts any `original_start` (upstream `assertOccurrence`) and is not atomic: the series is cut before the tail event is inserted.
  - `claim_reminder` (`lib.rs:1175`) discards the duplicate-insert error, so two tabs both get `claimed: true`; upstream answers `taken`.
  - Tests that call DCalendar code for the "following" split, upcoming reminders and claims. `test_reminder_start_of_occurrence_calculation` exercises only chrono.

### U3.2 Proposals
- **Status:** todo
- **Done:** atomic claim out of `pending`; the decision returns to core through `agent-mesh/complete`.
- **Remaining:**
  - `list_proposals` never returns `can_share`, and `ProposalDialog.svelte:41` hides the share checkbox without it, so accepted meetings are always private.
  - No roster-membership check on accept (upstream `ProposalDecisions:69-74`; use core `POST /api/sdk/v1/agent-mesh/member`); a removed member still gets a booked meeting.
  - The sweep expires after 7 days instead of asking core whether the action still runs.
  - Accepted events use `'UTC'` and a 10-minute reminder (`lib.rs:1422`, `:1450`) instead of the owner's preferences.
  - Reject answers `{"ok":true}` even when core refused it (`:1521-1526`); upstream returns 422.
  - A case in `crates/dlabs-http/tests/agent_mesh_test.rs`.

### U3.3 Shared projects list
- **Status:** done

### U3.4 `dcalendar.propose_slot`
- **Status:** todo
- **Remaining:** refusals put `summary` at the top level while core reads `out.result`, so the peer sees `failed` with no reason (`availability.rs:274-345`); the insert error is discarded (`:366`), so a failed store still answers `pending`; control characters in the title are not stripped; slots are stored as `+00:00` instead of `Z`; no tests.

## U4 - AiChat

### U4.1 Finish the slash-command skill scan
- **Status:** todo
- **Done:** parsing and project → user → plugin precedence.
- **Remaining:**
  - The manifest still grants read on the whole `home` scope (`widgets/AiChat/manifest.json`). The file permission model only supports whole scopes: add a narrower scope for `~/.claude` in the plugin host and use it.
  - `installPath` is cut at the first `.claude/` substring (`routes.rs:111`), so a path outside home maps into `~/.claude/...`, and Windows `\` paths are skipped. Check the path is under home and normalise separators.
  - "Project" skills are read from `<installed>/projects/.claude/skills`; upstream reads the app root.
  - The precedence test copies the dedup loop (`aichat_parity_test.rs:110-145`); test `handle_commands` itself.

### U4.2 Fix `test_agent_confirmations`
- **Status:** todo
- **Remaining:** commit `9879644` changed the expected approve result to `failed`, which is only the error path (`confirmations.rs:156`); the test now passes because the test core has no agent mesh (HTTP 503). Upstream `AgentMeshToolsTest.php:159-161` expects `done` for a local action and `pending` for a peer one. Give the test core an agent mesh and assert both upstream outcomes; keep a separate case for the 503 path.

### U4.3 One AI config for core and AiChat
- **Status:** todo
- **Done:** AiChat reads `setting("ai")`, writes through `PUT /api/ai/config`, and the value survives a restart.
- **Remaining:**
  - The PUT result is ignored (`widgets/AiChat/src/settings.rs:187`); return an error when core refuses.
  - No one-time migration: the old `ai_chat_config` KV is still a fallback (`:162`) and still written on every save. Migrate once, then stop writing it.
  - Before the first save AiChat reports `enabled=true` while core's default is `false` (`crates/dlabs-core/src/services/ai_config_service.rs:134`). Use core's value.
  - Restore the deleted initial `enabled` assertion (`crates/dlabs-http/tests/aichat_widget_test.rs` near line 270) as a check that both sides agree.

## U5 - DProject and DCode (own repos)

### U5.1 DProject schedule routes
- **Status:** todo
- **Done:** schedule, baseline and S-curve routes share CPM with the agent; creator check; `p2p` granted.
- **Remaining:**
  - Still stubs: `schedule_batch` (`routes.rs:407`), `preview_schedule` (`:429`), `sync_dependencies` (`:433`), the holiday routes (`:514-524`). Without holidays and dependencies CPM never sees user data.
  - `schedule_task` ignores `cascade` and returns `"moved": 0` (`:426`); upstream `TaskController::schedule` moves successors.
  - `capture_baseline` does not send the re-plan notice to each PIC.
  - Unset plans read as 0%: `planned_progress = COALESCE(NULLIF(?, ''), 0)` (`db_repo.rs:1402`, `:1465`) feeds `COALESCE(plan_percent, planned_progress)` (`agent.rs:154`), so peers see `actual - 0` instead of null.
  - Tests run only against `mock::` statics; cover the SQL paths.

### U5.2 DCode owner inbox and audit runner
- **Status:** todo
- **Done:** decision D13; `dcode.audit_repo` removed from the card; inbox routes follow upstream.
- **Remaining:** delete the dead runner code (`mesh::audit_repo`, `RUNNER_MARKER`, `audits_next/complete` and their routes at `routes.rs:100-101`, `mesh.rs:17-24`, `:316-470`); remove `audit_repo` from the SRS docs; reuse the loopback helper in `mesh.rs:38` instead of the copy in `core_api`; port upstream `PathGuard`.

### U5.3 Agent-mesh gaps for package capabilities
- **Status:** done
- **Note:** follow-ups are U10.7-U10.9.

## U6 - DChat follow-ups

### U6.1 Transfer hardening
- **Status:** todo
- **Done:** localized failure reasons, unique-key guard.
- **Remaining:** see U10.4 (prune), U10.5 (stuck install), U10.6 (unique keys); also pin sync never runs (upstream runs `p2p:blob-pins:sync` at node boot; nothing calls `sync_blob_pins`), the registry is rebuilt per request instead of living in `AppState`, a failing package in `collect_package_pins` (`p2p_pins.rs:93`) is dropped without a warning, and no test calls `POST /api/p2p/blobs/pins/sync` although the E2E snapshot says it is covered.

## U9 - Release check

### U9.1 End-to-end check on two nodes
- **Status:** todo
- **Remaining:** the checklist in section 4 of the [parity E2E snapshot](../../20-research/20261126-parity-e2e.md); record results in a new dated research file.

### U9.2 Reference docs
- **Status:** todo
- **Remaining:** [80-updates](../../00-reference/80-updates.md) does not describe the desktop updater; `30-runtime-paths.md:21` and `75-native-release.md:102` still name `dlabs-os.app` / `dlabs-os.exe` (see U10.10).

## U10 - Review fixes

Defects found while checking U0-U9. Fix each with a regression test.

### U10.1 Package install skips permission consent
- **Status:** done
- **Done:** unified host permission parsing in `PackagePermissions::from_manifest_value` (reading `server.permissions` with fallback to object `permissions`, parsing every field including `p2p`, `packages`, `http.outbound`, `keyvault`, `manage_packages`, `realtime`, `events`, `licensing`, and failing closed on malformed manifests), shared by installer and runtime, with `PermissionDiff::diff` covering all host permission kinds (`installer_test`: 15 passed).

### U10.2 Runtime-installed widgets
- **Status:** done
- **Done:** fixed array-shaped `surfaces` detection on archive open/install (`crates/dlabs-plugin-host/src/installer.rs`), extracted shared `prebuiltLoader.js`, synchronized `widgetLoader.js` with `GET /api/widgets` via reactive `widgetSurfaces` store (`WidgetHost.svelte`, `Window.svelte`, `Desktop.svelte`, `intentStore.js`), and covered runtime widget install + serving in `packages_test::test_packed_widget_install_lists_and_serves_prebuilt_frontend`.

### U10.3 `key issue --force` destroys the existing key
- **Status:** todo
- **Do:** `apps/server/src/key_cli.rs:120-129` deletes the envelope before the new passphrase is read and checked and before the new key is generated; the delete error is ignored and the failed-attempts file is not reset. Generate and write the new envelope to a temporary file first, then replace atomically; reset the attempts file.
- **Verify:** a test where `--force` with a weak passphrase leaves the old envelope intact.

### U10.4 Pin prune unpins DMarket artifacts
- **Status:** todo
- **Do:** `prune: true` in `crates/dlabs-http/src/p2p_pins.rs:114-122` unpins everything not reported by a package `pinned-blobs` source, and only DChat registers one. DMarket pins release artifacts and payment proofs itself (`plugins/DMarket/src/delivery.rs:133`, `:218`), so they get unpinned and can be garbage-collected. Add a DMarket source, or refuse prune until every pin writer has a source; never prune when a source errors.

### U10.5 Interrupted DChat install is stuck
- **Status:** todo
- **Do:** the atomic `accepted → installing` claim (`plugins/DChat/src/transfer.rs:684-690`) makes a retried job return `Ok` when the state is already `installing`, so after a crash the job stays `installing` and its blob stays pinned. Allow a re-delivered job to claim from `installing`.

### U10.6 Job unique keys are global
- **Status:** todo
- **Do:** `_unique_key` lands in the global `core_jobs.unique_key` (`crates/dlabs-plugin-host/src/capabilities/bus.rs:45`), so one package can suppress or overwrite another package's job. Prefix the key with the package slug.

### U10.7 Core hardcodes package capability ids
- **Status:** todo
- **Do:** `crates/dlabs-agent-mesh/src/limits.rs:120-128` names `dcode.*`, `dproject.*` and the removed `dcode.audit_repo`, against the rule that core has no dependency on packages; the manifest `gate` keys already register the same rules, so each gate is installed twice. Keep only the manifest-driven gates. Align the `dcode.activity` range (core 367 days, upstream 366, DCode handler 92 at `plugins/DCode/src/agent.rs:12`) with upstream.

### U10.8 Scoped tools trust a model-supplied repo path
- **Status:** todo
- **Do:** scoped tools run as `Caller::owner()` (`crates/dlabs-http/src/agent_mesh.rs:948`); for capabilities without a token `repo_path`, a model-supplied `_repo_path` passes through. Always strip `_repo_path` before applying the token's binding.

### U10.9 Scoped tokens stored in plaintext
- **Status:** todo
- **Do:** `crates/dlabs-agent-mesh/src/answering.rs:224` stores tokens in clear text; upstream encrypts with `Crypt::encryptString`. Store only the hash (lookups already use sha256) or encrypt with `dlabs-crypt`.

### U10.10 App rename side effects
- **Status:** todo
- **Do:** `ef1efbb` renamed `productName` to "Dlabs OS" (`apps/desktop/tauri.conf.json:3`). The main binary and the Windows per-user install folder follow `productName`, so updates may land next to an old install, and the spelling differs from the DLabsOS brand. Decide the product name with the owner, set `mainBinaryName` explicitly, check the updater migrates an existing install, and update `30-runtime-paths.md` and `75-native-release.md`.
