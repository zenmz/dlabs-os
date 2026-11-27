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
- **Status:** done
- **Done:** `apps/server/src/update_cli.rs` resolves core & package roots via `Config::adopt_package_workspace_root` (preventing nested `.git` folders like `plugins/DProject` from impersonating core and discovering DProject/DCode), propagates DB errors in `--terjadwal` and `run_rebuild` migrations instead of assuming auto-on/skipping silently, invokes `RunnerClient::reload` + `p2p_cli::reload_listener` on rebuild, ships `daemons/drunner/units.d/core-self-update.json` calling `dlabs-server update apply --terjadwal`, and verifies workspace adoption, package repos, skip reasons, `--terjadwal` DB errors, and scheduled unit discovery in `core_commands_test`.

### U1.2 Desktop core updates through the Tauri updater
- **Status:** todo
- **Done:** `DesktopUpdater` trait (`check`, non-restarting `apply`, `restart`), Tauri implementation (`apps/desktop/src/main.rs`), `"core"` row in `/updates`, apply persists `last_run` and returns the HTTP response before scheduling asynchronous restart (`crates/dlabs-http/src/packages/mod.rs`), `check()` errors surface during apply, headless bundles without `.git` or `DesktopUpdater` omit `"core"` and return `state: "unavailable"` on `/updates/core`, ordered test in `packages_test`, and desktop updater documentation in [80-updates](../../00-reference/80-updates.md).
- **Remaining:**
  - Manual test on a packaged build against a test release feed, recorded in the E2E doc. Owner action: the updater verifies a minisign signature, so this needs the release signing key (DVault/keychain) and a published feed; the current endpoint (`zenmz/dlabs-os` releases) answers 404.

### U1.3 Daily license gate snapshot on desktop load
- **Status:** done

### U1.4 Forward P2P feed frames to packages
- **Status:** done
- **Done:** kept `p2p.feeds` and `p2p.mailboxes` grants separate in `dlabs-plugin-host` (`permissions.rs`, `dispatch.rs`, `installer.rs`) and `plugins/DMarket/manifest.json`; exposed `P2pHandle::feed_subscribe`, `feed_inventory`, `feed_get_frame`, and `contact_ids` (`dlabs-p2p`); added DMarket `p2p-feeds` extension (`plugins/DMarket/src/lib.rs`); updated `P2pInbound` (`crates/dlabs-http/src/plugin_runtime.rs`) to auto-subscribe declared package feeds with known contacts, replay missing feed inventory, and retry failed feed frames during `drain()` until `p2p_mailbox_dead_letters`; and verified separate grants + live `P2pInbound` catch-up, retry, and `run()` delivery in `dmarket_plugin_test` + `installer_test` + `DMarket` parity tests. (Manual `catalog:catch-up` artisan CLI omission documented under U2.4.)

### U1.5 Fix the licensing cross-verification test
- **Status:** done
- **Done:** replaced live `php -r` subprocess invocation in `cross_verification_test.rs` with recorded `bidirectional_bridge` vectors in `fixtures/php_vectors.json` (generator command in doc comment) and removed the untracked `app` symlink.
- **Note:** the keyvault twin (`crates/dlabs-keyvault/tests/envelope_cross_verification_test.rs`) shelled out to `php` with the same absolute `vendor/autoload.php` path and died once the Laravel app left; it now asserts that the sealer rebuilds the recorded PHP AAD and opens what it sealed.

### U1.6 Frontend build and browser check of changed UI
- **Status:** done
- **Done:** ran a dev-profile instance (`15758`, throwaway workspace, fresh data dir) in headless WebKit and attached four screenshots to [section 5 of the E2E snapshot](../../20-research/20261126-parity-e2e.md#5-ui-verification-2026-11-27-dev-profile): daemon panel in EN and ID, DSystem after installing a `.dlpkg`, and after uninstalling it.
- **Note:** the pass exposed two real defects, both fixed: rolldown tree-shook the shared Svelte shim entries, so every package frontend using named `svelte` imports failed to load (DSystem crashed with "Importing binding name 'getContext' is not found"); and the daemon panel printed a hardcoded production runner URL instead of admitting the runner was offline.

### U1.7 Frontend of packages installed at runtime
- **Status:** done
- **Done:** decision D14 (prebuilt `frontend/dist` required); `validate_prebuilt_frontend` on open and pack; `bundle_url` and registry reload for plugins; `widgetLoader.js` synced with `GET /api/widgets` (U10.2); added `scripts/build-package-frontend.mjs`, `cargo xtask package-build`, `PackageInstaller::build_frontend_if_missing` invoked by `dlabs-server package pack` and `HostPackageAdmin::pack`, added missing `svelte/internal/init-operations` importmap shim in `shell.rs` + `vite.config.js`, and rebuilt all shareable package `frontend/dist` bundles (including replacing stale `DContainer` dist).
- **Note:** a packed `dcontainer-0.1.0.dlpkg` installs and renders in a fresh workspace (section 5 of the E2E snapshot). The shared Svelte shim fix from U1.6 is what makes those prebuilt bundles link at all. Installing a package that arrived over P2P stays in U9.1.

## U2 - DMarket

### U2.1 Manifest permissions
- **Status:** done
- **Done:** removed unused `kv` and `files` (`data`/`storage`) grants and narrowed `settings: ["*"]` to `settings: ["dmarket_mirror_enabled"]` in `plugins/DMarket/manifest.json`; verified with `dmarket_plugin_test` parsing the real manifest.

### U2.2 Rewrite the DMarket HTTP test
- **Status:** done
- **Done:** rewrote `crates/dlabs-http/tests/dmarket_plugin_test.rs` using real `RootPolicy` + `AuthorityIngestPipeline` + `LicenseBundle` + `Canonical::sign` fixtures across catalog, orders, mailbox frames, licenses, packages, and pin sync (removing synthetic `verify_status='valid'` SQL inserts and direct `status = 'accepted'` SQL mutations), parsing permissions directly from `plugins/DMarket/manifest.json`, fixing the status-200 quarantine comment, and verifying double-submit idempotency, unknown offer 422, revoked license + `freshness` + `gate_readiness`, missing bytes 409, withdrawn release 422, unknown release 404, verified package install, `order-approved` queuing `dmarket.fetch-artifact`, and mailbox frame filtering/deduplication (`6 passed; 0 failed`).

### U2.3 Create the buyer key
- **Status:** done
- **Done:** updated `apps/server/src/key_cli.rs` (`dlabs-server key issue` / `key:issue`) to English messages, reads passphrases from stdin by default (suppressing echo via `stty -echo` guard and prompting twice on TTY or verifying two piped lines) while deprecating `--passphrase`, fails closed when `Config::load` errs instead of falling back to relative `./storage`, rejects missing option values and unknown flags, rejects unsupported `--network` values outside `NETWORK_ID`, and verified CLI issuance + end-to-end DMarket signed order submission in `apps/server/tests/core_commands_test.rs` (`14 passed`).

### U2.4 Remaining DMarket gaps
- **Status:** done
- **Done:** recorded decisions D15–D17 in [70-decisions-and-risks](70-decisions-and-risks.md) covering seller-side accept/reject/expire separation, omitted upstream DMarket console commands (`catalog:catch-up` replaced by `P2pInbound::sync_feeds()`), and explicit fail-closed `"pinned-blobs"` pin registration (U10.4).

## U3 - DCalendar

### U3.1 Finish the interrupted DCalendar fixes
- **Status:** done
- **Done:** "this and following" splits the series (`plugins/DCalendar/src/lib.rs`), scope `all` writes every field, occurrences keep their duration, expanded recurring all-day occurrences carry per-occurrence `start_date`/`end_date`, `expand_event_with` and `count_occurrences_before` share timezone-aware `build_rrule_set` (`DTSTART;TZID=...`), `"following"` validates `original_start` and payload before mutating (inserting tail before truncating head with rollback), `claim_reminder` catches SQLite `UNIQUE` constraint conflicts (and concurrent scheduler races) as `taken`, and real unit + WASM HTTP tests pass (`recurrence_parity_test`: 12, `availability_test`: 3, `wave_a_plugins_test`: 5).

### U3.2 Proposals
- **Status:** done
- **Done:** atomic claim out of `pending`, decision return to core via `agent-mesh/complete`, `can_share` field in `list_proposals` matching shared projects (`ProposalDialog.svelte`), roster-membership check via `POST /api/sdk/v1/agent-mesh/member` on accept (`422 dcalendar::errors.proposal_sender_left` + `rejected`/`not_member`), core liveness sweep via `POST /api/sdk/v1/agent-mesh/inbound-live` after 1 minute (`AgentMesh::inbound_is_live`), owner `preferences` timezone & timed reminder offsets for accepted events, `422 dcalendar::errors.proposal_expired` when core refuses reject, and end-to-end tests in `agent_mesh_test`.

### U3.3 Shared projects list
- **Status:** done

### U3.4 `dcalendar.propose_slot`
- **Status:** done
- **Done:** wrapped `handle_propose_slot` failure responses in `{ status: "failed", corr_id, result: { summary } }` matching `agent_mesh_runtime.rs`, propagated `db::execute` errors instead of discarding them, stripped/collapsed ASCII control characters in titles via `sanitize_proposal_title`, formatted candidate slots in UTC `Z` (`SecondsFormat::Secs`) instead of `+00:00`, rebuilt `plugins/DCalendar/server/backend.wasm`, and added unit + live WASM tests in `availability_test` (4 passed) and `agent_mesh_test` (14 passed).

## U4 - AiChat

### U4.1 Finish the slash-command skill scan
- **Status:** done
- **Done:** added narrower `"home.claude"` (`~/.claude`) and `"workspace.claude"` (`{workspace_root}/.claude`) scopes to `PluginHostServices` (`crates/dlabs-plugin-host/src/state.rs`, `crates/dlabs-http/src/plugin_runtime.rs`), replaced AiChat's broad `"home"` / `"projects"` file permissions in `widgets/AiChat/manifest.json` with `"workspace.claude"` + `"home.claude"`, added `plugin_skills_subpath` (`widgets/AiChat/src/routes.rs`) normalizing `\` separators and verifying `installPath` is under `kernel.home_dir/.claude`, rebuilt `widgets/AiChat/server/backend.wasm`, and replaced the copied dedup loop in `widgets/AiChat/Tests/aichat_parity_test.rs` with direct `handle_commands` tests alongside live WASM checks in `crates/dlabs-http/tests/aichat_widget_test.rs` and `dlabs-plugin-host`.

### U4.2 Fix `test_agent_confirmations`
- **Status:** done
- **Done:** attached a live `AgentMesh` with local capability handler, project roster, and peer `AgentCard` in `setup_aichat_app_with_mesh` (`aichat_widget_test.rs`) asserting upstream `done` (local) and `pending` + outbound `agent.action_request` (peer) outcomes, alongside a separate 503 unavailable case (`test_agent_confirmations_returns_failed_when_mesh_unavailable`).
- **Note:** the inserted confirmations carried a hardcoded `created_at`, so they aged past the 24-hour TTL and both tests started failing a day later; the fixtures now use `datetime('now')`.

### U4.3 One AI config for core and AiChat
- **Status:** done
- **Done:** aligned `GuardConfig::default().enabled` (`false`) with `ai_config_service.rs`, propagated HTTP transport and non-2xx refusal errors from `PUT /api/ai/config` in `SettingsStore::update_config` (`widgets/AiChat/src/settings.rs`), replaced continuous `ai_chat_config` KV fallback/writes with a one-time migration (deleting legacy KV once pushed), rebuilt `widgets/AiChat/server/backend.wasm`, and restored initial `enabled` agreement + migration + refusal tests in `aichat_widget_test` and `aichat_parity_test`.

## U5 - DProject and DCode (own repos)

### U5.1 DProject schedule routes
- **Status:** done
- **Done:** implemented real DProject schedule (`schedule::cascade`, `schedule::validate_dependencies`, `preview_task_schedule`, `apply_task_schedule` with cascading moves, `schedule_batch`), `sync_dependencies`, holiday CRUD routes (`list_holidays`, `create_holiday`, `delete_holiday`), `p2p_endpoint_id` + `notify_prefs` CRUD via `0003_people_endpoint_and_deps.sql`, per-PIC `replan` P2P mailbox notices in `capture_baseline` when shifting vs the prior active baseline, and `NULLIF(?, '')` preservation for unset S-curve `planned_progress`; rebuilt `plugins/DProject/server/backend.wasm` and verified across native tests (`agent_schedule_test`: 16, `dproject_parity_test`: 5) and live SQLite WASM HTTP integration tests (`dproject_and_dcode_test`: 3 passed).

### U5.2 DCode owner inbox and audit runner
- **Status:** done
- **Done:** decision D13; `dcode.audit_repo` removed from the card; inbox routes follow upstream.
- **Note:** the runner code, `dcode_audits`, and the Python daemon entry points were already gone; the two `agent/audits/*/asks` routes stay as honest `503 unavailable`. Removed the retired capability from the SRS (`fr-17`, the `audit-repo` glossary entry, three concept chapters), the README card list, and the pending-work tracker (kept as `reference` with the D13 reason); deleted the dead `MeshAuditRepoTest.php`. `routes_tasks::core_api` already delegates to `mesh::core_request`, so no loopback copy remains. Ported the rest of upstream `PathGuard`: `Workbench::pathKey` case folding on macOS/Windows, `respellUnderRoot` (a path spelled in another case resolves to the root's spelling, longest root first, dev/ino checked), and the case-folded lexical check behind `alasanTolak`, with five unit tests covering upstream `PathGuardTest`. Fixed the unconditional `core_mock` re-export that broke every `wasm32-wasip2` build, and rebuilt `server/backend.wasm`.

### U5.3 Agent-mesh gaps for package capabilities
- **Status:** done
- **Note:** follow-ups are U10.7-U10.9.

## U6 - DChat follow-ups

### U6.1 Transfer hardening
- **Status:** done
- **Done:** localized failure reasons, unique-key guard.
- **Note:** the pin gaps are closed: `PinnedBlobRegistry` moved into `AppState::pinned_blobs` (one registry per process, sources re-bound per sync instead of a fresh registry per request), `plugin_runtime::start_package_runtime` runs a prune-free `sync_at_boot` after the packages load (upstream `p2p:listen` behaviour), and a non-declared package whose `pinned-blobs` extension fails is logged instead of dropped silently. U10.4–U10.6 covered prune, stuck installs, and job keys. `p2p_pins_test` now exercises the boot sync and two HTTP calls on the same registry; `dmarket_plugin_test` keeps the prune-refusal case.

## U9 - Release check

### U9.1 End-to-end check on two nodes
- **Status:** todo
- **Remaining:** the checklist in section 4 of the [parity E2E snapshot](../../20-research/20261126-parity-e2e.md); record results in a new dated research file.
- **Blocker:** two dev instances run side by side with distinct identities (section 6), but `lan-neighbors` is empty: mDNS is blocked on this Mac and no relay is configured, so the nodes cannot find each other. The checklist needs a second physical host on the LAN or the relay/TURN the infra team still owes for DChat calls.

### U9.2 Reference docs
- **Status:** done
- **Done:** [80-updates](../../00-reference/80-updates.md) documents the desktop updater (`TauriDesktopUpdater`, `"core"` row, `unavailable` for headless bundles); [30-runtime-paths](../../00-reference/30-runtime-paths.md) names the macOS bundle `DLabsOS.app`; [75-native-release](../../00-reference/75-native-release.md) keeps `dlabs-os.exe` because `mainBinaryName` pins the executable (D18).

## U10 - Review fixes

Defects found while checking U0-U9. Fix each with a regression test.

### U10.1 Package install skips permission consent
- **Status:** done
- **Done:** unified host permission parsing in `PackagePermissions::from_manifest_value` (reading `server.permissions` with fallback to object `permissions`, parsing every field including `p2p`, `packages`, `http.outbound`, `keyvault`, `manage_packages`, `realtime`, `events`, `licensing`, and failing closed on malformed manifests), shared by installer and runtime, with `PermissionDiff::diff` covering all host permission kinds (`installer_test`: 15 passed).

### U10.2 Runtime-installed widgets
- **Status:** done
- **Done:** fixed array-shaped `surfaces` detection on archive open/install (`crates/dlabs-plugin-host/src/installer.rs`), extracted shared `prebuiltLoader.js`, synchronized `widgetLoader.js` with `GET /api/widgets` via reactive `widgetSurfaces` store (`WidgetHost.svelte`, `Window.svelte`, `Desktop.svelte`, `intentStore.js`), and covered runtime widget install + serving in `packages_test::test_packed_widget_install_lists_and_serves_prebuilt_frontend`.

### U10.3 `key issue --force` destroys the existing key
- **Status:** done
- **Done:** removed premature `remove_file`, validated passphrase and sealed new envelope before atomic temporary-file write + rename in `HotKeyVault::generate_or_replace`, and reset `FailedAttemptTracker` only after replacement succeeds (`core_commands_test`, `hot_vault_test`).

### U10.4 Pin prune unpins DMarket artifacts
- **Status:** done
- **Done:** added `pinned-blobs` (`list`) extension to `plugins/DMarket` (`manifest.json`, `lib.rs`, `delivery::pinned_blobs_json`, rebuilt `backend.wasm`) reporting verified non-withdrawn release `artifact_hash` and order `proof_blob_id`, and updated `dlabs-http::p2p_pins` to check declared `pinned-blobs` providers and refuse pruning whenever any pin source fails (`dmarket_plugin_test`).

### U10.5 Interrupted DChat install is stuck
- **Status:** done
- **Done:** updated `transfer::install_pushed` claim query to `state IN ('accepted', 'installing')` so interrupted jobs recover when re-delivered instead of returning `Ok` no-op; covered by native DChat test + `dchat_plugin_test`.

### U10.6 Job unique keys are global
- **Status:** done
- **Done:** prefixed `_unique_key` with the package slug in `bus_enqueue` (`crates/dlabs-plugin-host/src/capabilities/bus.rs`) so one package can no longer dedupe or overwrite another package's job, updated the DChat install dedupe assertion to the `dchat:` namespace, and added `capabilities_batch2_host_test::test_bus_enqueue_namespaces_unique_keys_per_package` proving same-package dedupe plus cross-package isolation.

### U10.7 Core hardcodes package capability ids
- **Status:** done
- **Do:** `crates/dlabs-agent-mesh/src/limits.rs:120-128` names `dcode.*`, `dproject.*` and the removed `dcode.audit_repo`, against the rule that core has no dependency on packages; the manifest `gate` keys already register the same rules, so each gate is installed twice. Keep only the manifest-driven gates. Align the `dcode.activity` range (core 367 days, upstream 366, DCode handler 92 at `plugins/DCode/src/agent.rs:12`) with upstream.
- **Note:** `PolicyGates::install_default_gates`, `validate_audit_items`, and their tests are gone; the only registration left is `agent_mesh_runtime::register_package` reading `reads_repo`, `gate`, and `gate_max_days` from the manifest. `ACTIVITY_RANGE_MAX_DAYS` is 366 to match upstream, and the DCode handler's cap is already `MAX_DAYS = 366` (`plugins/DCode/src/agent.rs:13`), so the three ranges now agree.

### U10.8 Scoped tools trust a model-supplied repo path
- **Status:** done
- **Do:** scoped tools run as `Caller::owner()` (`crates/dlabs-http/src/agent_mesh.rs:948`); for capabilities without a token `repo_path`, a model-supplied `_repo_path` passes through. Always strip `_repo_path` before applying the token's binding.
- **Note:** `invoke_scoped_tool` drops `_repo_path` from the model's arguments before the token's binding is applied, so a capability with no repo binding forwards none. Covered by `scoped_agent_mcp_serves_only_capability_tools_and_enforces_scope`.

### U10.9 Scoped tokens stored in plaintext
- **Status:** done
- **Do:** `crates/dlabs-agent-mesh/src/answering.rs:224` stores tokens in clear text; upstream encrypts with `Crypt::encryptString`. Store only the hash (lookups already use sha256) or encrypt with `dlabs-crypt`.
- **Note:** `token` now holds a `dlabs-crypt` envelope sealed with `APP_KEY` (`set_encrypter` from `attach`); a row sealed under a retired key is dropped and the token reissued instead of failing the ask. Without `APP_KEY` the mesh seals with a per-process key, so tests and dev never write plaintext either.

### U10.10 App rename side effects
- **Status:** done
- **Do:** `ef1efbb` renamed `productName` to "Dlabs OS" (`apps/desktop/tauri.conf.json:3`). The main binary and the Windows per-user install folder follow `productName`, so updates may land next to an old install, and the spelling differs from the DLabsOS brand. Decide the product name with the owner, set `mainBinaryName` explicitly, check the updater migrates an existing install, and update `30-runtime-paths.md` and `75-native-release.md`.
- **Note:** decision D18: `productName` is `DLabsOS`, `mainBinaryName` is pinned to `dlabs-os`, and tray, windows, splash, and docs use `DLabsOS`; no release was published, so no install needs migrating. The updater endpoint (`zenmz/dlabs-os` releases) answers 404, which stays open work under U1.2.
