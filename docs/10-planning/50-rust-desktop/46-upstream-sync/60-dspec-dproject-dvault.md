# Upstream sync: DSpec, DProject, DVault and storefront assets (S6-S9)

Port the newest upstream commits of the DSpec, DProject and DVault repos, plus the storefront icon/banner assets each package now declares for DMarket. Each package is its own git repo under `plugins/`; commit there. Rules, ranges and priority: [README](README.md).

Ranges: DSpec `e219056..origin/main`, DProject `20a53d6..origin/main`, DVault `4e23713..origin/main`. Apply status below was checked per file with `git -C plugins/X diff <base> origin/main -- <file> > /tmp/p.diff && git -C plugins/X apply --check /tmp/p.diff`. All PHP files (`Agent/`, `Http/`, `Support/`, `Fold/`, `Console/`, `Mcp/`, `lang/*.php`, `routes.php`, `Tests/Feature/*.php`) do not exist in the Rust repos, so they are ported by hand.

Upstream PHP is only in git objects; paths written `/tmp/upstream-sync/X/...` below refer to an extracted tree. Create it first: `mkdir -p /tmp/upstream-sync/X && git -C plugins/X archive origin/main | tar -x -C /tmp/upstream-sync/X` (X = DSpec, DProject, DVault).

### S6.0 DSpec base parity (re-open P5.7)
- **Status:** todo. The workplan marks P5.7 as done, but `plugins/DSpec/src/routes.rs` is mostly stubs. `src/lib.rs` declares only `crypto`, `db_repo`, `mcp`, `models` and `routes`, so `src/support/` and `src/crypto_wip/` are not compiled. `Tests/` has only `dspec_parity_test.rs`.
- **Upstream:** the controllers in `/tmp/upstream-sync/DSpec/Http/Controllers/`, the fold in `Fold/` (`FoldRunner`, `Rebuilder`, `Ingestor`, `Projection`), the agent in `Agent/` (`AuditRequest`, `RequirementScope`, `RosterPublisher`, `DSpecAgent`), and `Console/Commands/CatchUpCommand.php`.
- **Rust target:** `plugins/DSpec/src/{routes,db_repo,lib}.rs`, new modules for the fold, the audit and catch-up.
- **Change:** replace each stub that returns fixed JSON with the upstream behavior. Stubs found by grep in `routes.rs` (handler, line, upstream):
  - Generators: `generate_srs` 395, `generate_chat_to_srs` 399, `generate_diagram` 403, `generate_erd` 407 return canned text. Upstream `GeneratorController.php` `generateSrs` 46, `generateDiagram` 95, `generateErd` 139, `chatToSrs` 185: call `AiOneShotService::prompt` with `SrsAiPrompts`, fall back to `SpecTemplates`, and respond `{title|type, text|code, ai_generated, ai_blocked}`. `apply_template` 426 (upstream `applyTemplate` 319) is also a stub.
  - Audits: `list_audits` 526 returns `[]`; `decide_audit` 530 and `stop_audit` 535 return a fake ok. Upstream `AuditController.php` `index` 27 (`{audits:[…]}` from `dspec_audit_runs` + proposals), `decide` 120 (`{ok:true}`, 422 `dspec::api.write_rejected`), `stop` 147 (`{ok:true}`, 409 `dspec::api.audit_thread_closed`).
  - Members: `update_member` 479, `remove_member` 484, `reset_member` 489 echo the id; `set_steward` 494, `set_ai_policy` 498, `steward_start_from_tip` 502, `release_writer` 506 return fixed ok. `list_members` 461 and `add_member` 467 use `db_repo` but upstream `MemberController::index` 32 returns `{members, contacts_available}`. Upstream: `MemberController.php` `update` 83, `destroy` 91, `reset` 99, `steward` 107, `aiPolicy` 116 (through `MemberAdmin`, errors via `ApiMessage::error($e->key, …, $e->status)`).
  - Tags: `list_tags` 445 (`[]`), `create_tag` 449 (echoes the name), `tags_changelog` 457 (`[]`). Upstream `TagController.php` `index` 14, `store` 27, `changelog` 55 over `ReleaseTagService`.
  - Drift: `get_drift` 440 returns `drift_detected:false`. Upstream `DriftController::show` 10 over `SchemaDriftService`.
  - Repo and sync: `get_repo_status` 210, `run_steward` 220, `sync_project` 229 return fixed ok. Upstream `ProjectController.php` `repoStatus` 77, `runSteward` 84, `startFromTip` 112, `sync` 130.
  - Also stubs (same pattern, out of S6 scope but part of parity): `set_doc_status` 302, `choose_doc_rev` 307, `restore_doc` 312, `doc_backlinks`/`broken_links`/`link_targets` 367-376, imports 379-392, `get_trace` 430, `get_srs_view` 435, proposals accept/reject 516-521, tasks 545-570, `get_card` 575, invites 585-595, meetings 619-648, `get_tracker` 653, plants 658-667, attachments 670-677, exports 680-710, signatures 713-763, `read_notifications` 772.
  - Declare `mod support;` (and port or delete `crypto_wip/`) in `lib.rs`.
- **Tests to port:** the upstream `Tests/Feature/*Test.php` of each controller above, one Rust test file per controller under `plugins/DSpec/Tests/`.
- **Depends on:** -
- **Verify:** `cargo test --manifest-path plugins/DSpec/Cargo.toml`; `cargo test -p dlabs-http --test dspec_test`.

### S6.1 DSpec ✨ generator gate (AiGate) and discarding open proposals when AI is turned off
- **Status:** todo
- **Upstream:** `8388501`, plus `09be61f` (2 lines in `GeneratorController.php`, 8 in `Support/AiGate.php`).
  - New `Support/AiGate.php` (51 lines): `refusal(projectUid, ?self)` returns `machine` when `AiConfigService::get()['enabled']` is false or throws, `project` when `dspec_projects.ai_allowed` is false, `role` when `self` is null or `AuditRequest::allowed()` fails (creator or `editor` member), else `null`. `machineEnabled()` replaces the private `DSpecAgent::machineAi()`.
  - `GeneratorController.php`: `generateSrs`, `generateDiagram` and `chatToSrs` call the model only when `aiBlocked()` is null; otherwise the draft falls back to the template. The response stays **200** and gains `ai_blocked: "machine"|"project"|"role"|null`. `generateErd` is not gated.
  - `AiGate::discardIfRevoked(projectUid)`: when `ai_allowed` is false, `dspec_ai_proposals` rows in `queued`/`running` become `state='failed'`, `error=__('dspec::errors.ai_revoked')`; `ready` rows stay. `FoldRunner` calls it after a fold that changed the projection (warning log on failure).
  - Lang: `errors.ai_revoked` (en "The project creator turned AI off for this project.", id "AI dimatikan pembuat untuk project ini."). Frontend: `generator.aiBlocked.{machine,project,role}`.
- **Rust target:** `plugins/DSpec/src/routes.rs` generate handlers, a new `src/ai_gate.rs`, the fold module from S6.0, `plugins/DSpec/lang/{en,id}.json` (nested like the existing `write_rejected`). Columns already exist: `dspec_projects.ai_allowed`, `dspec_ai_proposals.state/error` (`server/migrations/0001_baseline.sql:20,529-532`). The machine switch is `crates/dlabs-core/src/services/ai_config_service.rs`, reached through a core capability; default off when unreadable.
- **Change:**
  - Port `AiGate` and the three gated generators with the exact response keys.
  - Call `discard_if_revoked` after a changed fold.
  - Frontend, apply clean: `frontend/App.svelte`, `frontend/components/GenerateSrsDialog.svelte`, `frontend/components/ChartsEditorDialog.svelte`, `frontend/lang/{en,id}.json`.
- **Tests to port:** `Tests/Feature/GeneratorControllerTest.php` → `plugins/DSpec/Tests/generator_gate_test.rs`:
  - `generate/diagram` gives `ai_blocked=machine` with the switch off, `project` with the switch on and `ai_allowed=false`, and sends no prompt; with both on, `ai_blocked=null`, `ai_generated=true`, exactly one prompt.
  - `discardIfRevoked` returns 2 for `queued`+`running`, leaves `ready`, sets `error` to `errors.ai_revoked`; returns 0 when `ai_allowed` is true.
- **Depends on:** S6.0
- **Verify:** `cargo test --manifest-path plugins/DSpec/Cargo.toml --test generator_gate_test`; rebuild the wasm (`CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path plugins/DSpec/Cargo.toml`, copy to `plugins/DSpec/server/backend.wasm`); `cargo test -p dlabs-http --test dspec_test`.

### S6.2 DSpec "Start audit" with a DCode picker (fr-35), scope validation, fail-closed identity
- **Status:** todo (blocked by D13 and S6.0). D13 (`docs/10-planning/50-rust-desktop/70-decisions-and-risks.md:21`) removed `dcode.audit_repo` from the Rust DCode card, and `crates/dlabs-agent-mesh` has no `dspec.audit_request` handler.
- **Upstream:** `dc4d7d0`, `f459ec6`, `09be61f`.
  - `routes.php:95-96`: `GET /api/plugins/dspec/projects/{project}/audits/candidates` and `POST /api/plugins/dspec/projects/{project}/audits` (JsonBody).
  - `AuditController::candidates` (55): `{candidates: [{endpoint_id, name, local}], blocked}`. `blocked` is `unavailable` with no agent registry or unreadable self, `package_gate` when `AuditRequest::allowed()` fails, `private` when the project is private, else `null`.
  - `AuditRequest::candidates` (now public): a local DCode capability wins and is the only entry `{endpoint_id:'local', name:'', local:true}`; otherwise roster members (not self) whose peer card has `dcode.audit_repo` in `mode:'action'`, in roster order. `dcodePeer` takes the chosen peer only if it is a candidate, else the first.
  - `AuditController::start` (72): body `{requirements: string[], dcode_peer?: string}`. 422 `dspec::api.write_rejected` with no registry. Requirements are matched case-insensitively against `RequirementScope::references()` (number, or entity_id when unnumbered; no document read); any unknown item → 422 `dspec::api.audit_unknown_requirements` with `items` (first 10, comma-joined) and no run is written. Success: 200 `{status, reason, summary}` from `AgentRegistry::invoke(AuditRequest::ID, {project_ref, requirements, dcode_peer?}, Caller::owner())`.
  - `AuditRequest::refusal`: `kernel->self()` throwing counts as null and the audit ends `rejected` with reason `package_gate` (fail closed).
  - Lang: `api.audit_unknown_requirements` (en "These requirements are not in the project: :items."). Frontend keys `audit.start`, `audit.started.{pending,done,rejected,unavailable,denied,failed}`, `audit.reason.{package_gate,private,expired,repo_unlinked,repo_mismatch}`, `audit.scope`, `audit.scopeHint`, `audit.dcodePeer`, `audit.dcodeLocal`, `audit.noDcode`, `audit.blocked.{package_gate,private,unavailable}`.
- **Rust target:** `plugins/DSpec/src/routes.rs` (two new routes before `/audits/:audit/decide`), a new `src/audit.rs`, `lang/{en,id}.json`, and `.extension("agent-mesh", "dspec.audit_request", …)` in `src/lib.rs` (pattern `plugins/DProject/src/lib.rs:47-50`). `dspec_audit_runs` already has `dcode_peer`, `state`, `reason` (`0001_baseline.sql:546-558`).
- **Change:**
  - Port both routes with the exact shapes and statuses above.
  - Frontend, apply clean: `frontend/api.js` (`auditCandidates`, `auditStart`), `frontend/components/AuditReviewDialog.svelte`, `frontend/lang/{en,id}.json`.
  - Under D13, Rust-only meshes always get `blocked: "unavailable"` or no candidates; only mixed meshes with PHP peers reach a DCode.
- **Tests to port:** `Tests/Feature/AuditRequestTest.php` (new cases) → `plugins/DSpec/Tests/audit_request_test.rs`:
  - candidates come from member cards; the chosen peer receives the `agent.action_request`; a local DCode replaces the list; `ai_allowed=false` → `blocked=package_gate` and `POST` gives `status=rejected`.
  - `requirements:["FR-999"]` → 422 with the localized message and no `dspec_audit_runs` row; an upper-cased known number → `done`, canonical number sent.
  - unreadable node identity when the DCode result arrives → run `rejected`, reason `package_gate`, no proposal.
- **Depends on:** S6.0; decision D13; U5.3.
- **Verify:** `cargo test --manifest-path plugins/DSpec/Cargo.toml --test audit_request_test`; `cargo test -p dlabs-agent-mesh`; `cargo test -p dlabs-http --test dspec_test`.

### S6.3 DSpec fold version only through rebuild; catch-up re-forwards finished audits
- **Status:** todo (blocked by S6.0: no fold engine and no catch-up runner). `dspec_fold_meta` exists only as a table (`0001_baseline.sql:263-268`, `fold_version`, `rebuild_reason`). The manifest daemon (`plugins/DSpec/manifest.json:38-55`) runs `["dspec","catch-up"]`, which no Rust binary provides.
- **Upstream:**
  - `90a6e14`: `FoldRunner` throws the new `Fold/RebuildRequired` when the stored version is below `Fold::VERSION` and there is no rebuild reason (it used to call `MigrationsPending::check()` and bump). `09be61f`: `dspec:hash --fold` calls `Rebuilder::ensureCurrent()` before `foldIfDirty`.
  - `d58833f`: `AuditRequest::reconcile()` re-runs `complete()` for `dspec_audit_runs` with `state != 'waiting'` and `updated_at >= now - ASYNC_MAX_MINUTES`; `caller='owner'` goes to `AgentRegistry::complete`, others to `ApprovalQueue::complete`; returns the count of successful claims (idempotent). `CatchUpCommand` calls it when an agent registry is bound and warns `console.audit_reconcile_failed` on error.
  - No migration: the summary of a run without a DCode payload is derived by `summaryOf(state, reason)`: `package_gate`, `private`, `expired`, other reason ("DCode menolak audit (…)"), `unavailable`, default "Audit tidak selesai.".
- **Rust target:** the fold module and `src/audit.rs` from S6.0/S6.2; `lang/{en,id}.json` (`console.audit_reconcile_failed`); a guest job `.job("catch-up", …)` (`crates/dlabs-plugin-sdk/src/package.rs:75`) replacing the manifest daemon. `crates/dlabs-plugin-host/src/{manager,dispatch}.rs` show no manifest schedule for guest jobs; the scheduler is `crates/dlabs-jobs/src/scheduler/`.
- **Change:** port `RebuildRequired`, the `ensureCurrent` call, `reconcile` and `summaryOf` as above.
- **Tests to port:**
  - `Tests/Feature/MigrationsPendingTest.php` → `plugins/DSpec/Tests/fold_version_test.rs`: a plain fold on an older projection throws `RebuildRequired` and keeps `VERSION-1`; a rebuild with a pending migration throws `MigrationsPending`; with an aborted-rebuild note in `dspec_preferences`, a plain fold throws and the note stays.
  - `AuditRequestTest.php` reconcile case → `plugins/DSpec/Tests/audit_request_test.rs`: first `reconcile()` = 1, second = 0, one `agent.action_result` with `status=rejected`, summary "Project ini ditandai privat.".
- **Depends on:** S6.0, S6.2
- **Verify:** `cargo test --manifest-path plugins/DSpec/Cargo.toml`; `cargo test -p dlabs-http --test dspec_test`.

### S6.4 DSpec frontend, design-system guard (nfr-13), docs
- **Status:** todo
- **Upstream:** `33ef28c`, `09be61f` (`Tests/Feature/DesignSystemConventionTest.php`, 128 lines), `f459ec6` (Charts preset follows the active kind), `e682a37` (docs).
- **Rust target:** `plugins/DSpec/frontend/**`, `plugins/DSpec/Tests/design_system_test.rs` plus a `[[test]]` in `plugins/DSpec/Cargo.toml`, `plugins/DSpec/docs/**`, `README.md`.
- **Change:**
  - Apply clean: `frontend/App.svelte`, `frontend/api.js`, `frontend/components/{AuditReviewDialog,ChartsEditorDialog,GenerateSrsDialog}.svelte`, `frontend/lang/{en,id}.json`, `README.md`, `docs/10-model-data.md`, `docs/50-ai.md`, `docs/pending-work.yml`. Use `git -C plugins/DSpec diff e219056 origin/main -- <file> | git -C plugins/DSpec apply`.
  - The guard scans `frontend/**/*.{svelte,js}` minus `__tests__/` and `lang/`; the Rust port must also skip `dist/`. Cases: AC-1 no hex/`rgb()` outside `--dlabsos-*` (exceptions: prefix `lib/export/`; `#fff` in `ManualSignatureDialog.svelte` and `ExportDialog.svelte`); AC-2 no raw `dlabsos-*` class (exceptions `dlabsos-modal-actions`, `dlabsos-modal-error`; `dlabsos-diagram`, `dlabsos-diagram-svg` in `DocsEditor.svelte`); AC-3 no import of `mermaid`, `@dbml/parse`, `dompurify`; AC-4 no `size=` on `Button|Input|Select|Tabs` and no `:global()` shrinking font/padding/height of btn/input/select/tab; AC-5 no file named `*toast*` and no `svelte-sonner`; AC-6 no `@dlabsos/*` in `package.json` deps and no `node_modules/@dlabsos`.
  - Rebuild the committed `frontend/dist` (it holds `mermaid.core-*.js` chunks today).
- **Tests to port:** `DesignSystemConventionTest.php` → `design_system_test.rs`, one test per AC with the same regexes and exceptions.
- **Depends on:** S6.1, S6.2 for the backend shapes the dialogs call.
- **Verify:** `cargo test --manifest-path plugins/DSpec/Cargo.toml --test design_system_test`; `pnpm build:package plugins/DSpec`; `pnpm build`.

### S7.1 DProject MCP tools for the AI Chat overlay
- **Status:** todo
- **Upstream:** `95a33fb`. Tools registered in `DProjectServiceProvider.php`:
  - Write (`#[AllowedWithPeerData]`, base `Mcp/Tools/ProjectWriteTool.php`), each gains `project_uid: string` ("Required in the AI Chat panel; ignored in the Assistant panel"): `dproject_create_module {project_uid, name*, description, parent_id, weight, status: todo|in_progress|done, start_date, end_date}`, `dproject_create_task {project_uid, module_id*, title*, description, assignee_id, status, priority, weight, estimated_hours, start_date, due_date}`, `dproject_update_module {project_uid, module_id*, name, description, parent_id, weight, progress_override, status, start_date, end_date}`, `dproject_update_task {project_uid, task_id*, title, description, assignee_id, status, priority, weight, progress, estimated_hours, start_date, due_date}`.
  - Read (`#[IsReadOnly]`, base `Mcp/Tools/ProjectReadTool.php`): `dproject_list_projects {include_shared: bool}` (max 50; returns `shared_not_listed`, `truncated`, `projects[{project_uid,name,status,start_date,end_date,progress,task_count,task_by_status,overdue_count,shared}]`); `dproject_read_project {project_uid}` (progress read, `modules` max 80, `people` max 50, `*_truncated`, `shared`, `project_ref`; no notes); `dproject_list_tasks {project_uid, module_id, status, open, overdue, assignee (≤120), text (≤120), due_from, due_until (Y-m-d), include_shared}` (max 100, due date first; `today, total, truncated, shared_projects_not_read`; `description` only for tasks without `origin_ref`).
  - Targeting (`Agent/AssistantScope.php`): `unscoped()` = no `AssistantScopeRegistry::current()`. A scoped chat always uses its own project and ignores `project_uid`; an unscoped chat (the overlay) must name an existing `project_uid`, else an error string. A chat of another app window gets `OTHER_PANEL`.
  - Writes become proposals when the project is shared (`origin_endpoint_id` set or memberships exist) or the chat is tainted; otherwise they apply at once and return `{ok, project, …}`. Reads touching shared projects or people mark the chat tainted and wrap data in `UntrustedText`.
- **Rust target:** `plugins/DProject/src/mcp.rs`, `src/routes.rs:593-598`, `src/db_repo.rs`, `manifest.json` `mcp.tools`; core `crates/dlabs-mcp/src/{tool.rs:28,registry.rs:115-123}`.
- **Change** (current Rust code, verified):
  - `resolve_project_id` (`mcp.rs:17-21`) takes an integer `project_id` arg and falls back to the first project. Replace with the upstream targeting on `project_uid`.
  - All five tools read the model-supplied `tainted` arg (`mcp.rs:33,67,110,135,171`) and are registered with `mcp_tool_with_schema`, without annotations. Read taint from `_meta["dlabs/chat_tainted"]` (default true, as `widgets/AiChat/src/mcp/mod.rs:33`); register with `mcp_tool_annotated` (`crates/dlabs-plugin-sdk/src/package.rs:60`).
  - `dproject_write` (`mcp.rs:100-124`) has no upstream counterpart and returns `{ok, action}` without writing. Delete it and its `manifest.json` entry.
  - Add the three read tools. The core passes the chat scope to packages only as `dlabs/chat_session` and `dlabs/chat_tainted` (`registry.rs:115-123`); add the scope (null for the overlay) and a way for a read tool to taint the chat [INFERENCE: no such path seen in `registry.rs`].
  - `apply_proposal` (`routes.rs:593-598`) only sets status `applied`; it must perform the write, or mark the proposal failed with a reason.
- **Tests to port:**
  - `Tests/Feature/AssistantOverlayTest.php` (260 lines) → `plugins/DProject/Tests/assistant_overlay_test.rs`: `read_tools_are_registered_and_read_only`, `list_projects_leaves_shared_ones_out_and_keeps_the_chat_clean`, `listing_shared_projects_wraps_them_and_marks_the_chat`, `an_invited_member_makes_a_project_shared`, `read_project_gives_ids_and_ref_without_notes`, `list_tasks_filters`, `tasks_of_a_named_shared_project_mark_the_chat`, `a_pic_also_used_in_a_shared_project_marks_the_chat`, `description_of_a_planted_task_stays_out`, `writes_to_an_unshared_project_happen_at_once`, `writes_to_a_shared_project_are_only_proposed_even_in_a_clean_chat`, `once_marked_the_chat_only_proposes`, `ids_of_another_project_are_refused`, `a_project_panel_reads_only_its_own_project`, `chats_of_other_windows_or_a_deleted_project_are_refused`.
  - `AssistantPanelTest.php`: `unscoped_chat_without_a_known_project_uid_cannot_write` (`project_uid:'missing'` → error).
  - Core: extend `crates/dlabs-mcp/tests/toggles_and_plugin_change_test.rs:144-151` so the scope `_meta` cannot be spoofed.
- **Depends on:** -
- **Verify:** `cargo test --manifest-path plugins/DProject/Cargo.toml`; `cargo test -p dlabs-mcp`; `cargo test -p dlabs-http --test mcp_backend_test --test dproject_and_dcode_test`; rebuild `plugins/DProject/server/backend.wasm`.

### S7.2 DProject refresh after AI Chat turns, plus docs
- **Status:** todo
- **Upstream:** `95a33fb`: `frontend/lib/windowBus.js` adds `onAssistantTurnEnd(fn, target)` listening to the window event `dlabsos:assistant-turn-end`; `HubWindow.svelte` and `ProjectWindow.svelte` call `refresh()` on it. Upstream AiChat dispatches the event (`core-ori/core/widgets/AiChat/frontend/AiChat.svelte:503,519`); the Rust repo has no dispatcher (grep in `resources/` and `widgets/*/frontend` finds none).
- **Rust target:** `plugins/DProject/frontend/lib/{windowBus.js,__tests__/windowBus.test.js}`, `README.md`, `docs/srs/dproject/req/{fr-24-panel-asisten,nfr-04-tool-baca-saja}.md`; `widgets/AiChat/frontend/AiChat.svelte`.
- **Change:** all six DProject files apply clean. Add `window.dispatchEvent(new CustomEvent('dlabsos:assistant-turn-end'))` at the end of each reply in Rust AiChat, at the two spots matching upstream.
- **Tests to port:** `windowBus.test.js` (apply clean; runs under `pnpm test:js`).
- **Depends on:** S7.1
- **Verify:** `pnpm test:js`; `pnpm build:package plugins/DProject`; `pnpm build`.

### S7.3 DProject PageHeader with view history in project and hub windows
- **Status:** done. DProject `39095a6`; `createNavHistory` and `PageHeader` back/forward already exist in the Rust kernel.
- **Upstream:** `7c6505b` (+ the `95a33fb` lines above): `frontend/shell/{HubWindow,ProjectWindow}.svelte` use `createNavHistory` from `@dlabsos/ui` and `<PageHeader title canBack canForward on:back on:forward>`; `ProjectWindow` replaces `<PageHeader nav={false} …>`.
- **Rust target:** the same two files.
- **Change:** both apply clean (range diff). Rust `resources/js/kernel/components/ui/index.js` exports no `createNavHistory`.
- **Tests to port:** none.
- **Depends on:** S1.1 (PageHeader, createNavHistory).
- **Verify:** `pnpm build:package plugins/DProject`; `pnpm build`; browser check: back/forward between board, Gantt and hub screens.

### S7.4 DProject due-date reminders without PHP
- **Status:** todo. `plugins/DProject/manifest.json:50` grants `process: ["git", "php"]` and the daemon at `:95-110` runs `php {ROOT}/artisan dproject:notify-due` (cron `0 8 * * *`), which does not exist on a Rust install.
- **Upstream:** `Console/Commands/DProjectNotifyDueCommand.php` (not in the range): tasks with an assignee, a due date within `Workload::DUE_SOON_DAYS` or past, not `done`, in non-mirror projects; skip people without `p2p_endpoint_id` or with `notify_due` off; dedupe on `dproject_due_reminders` (kind `soon`/`overdue`, due date); `Notifier::notifyDue`; `--dry-run`.
- **Rust target:** `plugins/DProject/src/` (a `.job("notify-due", …)`), `manifest.json`. The table exists (`server/migrations/0001_baseline.sql:212`).
- **Change:** port the command as a guest job scheduled daily, then drop the PHP daemon and `"php"` from `process`. If no guest schedule is available, remove the daemon and record reminders as missing.
- **Tests to port:** `Tests/Feature/NotifyDueCommandTest.php` → `plugins/DProject/Tests/notify_due_test.rs`: soon and overdue both remind; far due date not; done not; second run no duplicate; moving the due date re-arms; dry run sends and records nothing; no PIC or no due date skipped; switch off leaves no record; no p2p contact leaves no record; mirror projects do not remind.
- **Depends on:** -
- **Verify:** `cargo test --manifest-path plugins/DProject/Cargo.toml --test notify_due_test`.

### S8.1 DVault three-pane shell with a foldable sidebar
- **Status:** done. DVault `49b9ca4`.
- **Upstream:** `0717e64`: `frontend/App.svelte` (184 lines changed) uses `ListPane`, `ListSection` and the foldable `Sidebar`.
- **Rust target:** `plugins/DVault/frontend/App.svelte`.
- **Change:** apply clean. Rust `@dlabsos/ui` has no `ListPane`/`ListSection`.
- **Tests to port:** -
- **Depends on:** S1.2
- **Verify:** `pnpm build:package plugins/DVault`; `pnpm build`; browser check of the fold and three panes.

### S8.2 DVault list and detail panes with the pane toolbar
- **Status:** done. DVault `49b9ca4` (backend repaired in `449ba05`, host `core.machine-id` in core `0f76693`).
- **Upstream:** `0717e64`: `frontend/components/{EntryDetail,EntryForm,EntryList,IncomingList}.svelte`, `frontend/lang/{en,id}.json`.
- **Rust target:** the same files under `plugins/DVault/frontend/`.
- **Change:** all apply clean; no backend change.
- **Tests to port:** -
- **Depends on:** S8.1, S1.2
- **Verify:** `pnpm build:package plugins/DVault`; `cargo test -p dlabs-http --test dvault_plugin_test` (regression only).

### S9.1 Storefront images and manifest `storefront` metadata (DSpec, DProject, DVault)
- **Status:** todo
- **Upstream:** DSpec `3863d16`, `5bea0a2`; DProject `a303bd3`, `8211a5c`; DVault `c854221`, `5395743`. DCode: see S5.8.
- **Rust target:** `plugins/{DSpec,DProject,DVault}/public/images/*`, the three `manifest.json`, `crates/dlabs-plugin-host/src/installer.rs:1066`.
- **Change:**
  - Copy new with `git -C plugins/X show origin/main:public/images/<f> > plugins/X/public/images/<f>`: DSpec `banner.jpg`, `icon.jpg`, `preview.svg`; DProject `banner.jpg`, `icon.jpg`, `icon.svg`, `preview.svg`; DVault `banner.jpg`, `icon.svg`, `preview.svg`.
  - DProject `manifest.json`: apply clean.
  - DSpec and DVault `manifest.json`: `apply --check` fails. Add only the upstream `storefront` block by hand; keep Rust's `backend`, `version`, `capabilities`, `mcp.tools`, the DSpec daemon form, and the DVault `permissions` and `i18n.default`.
  - Core: `PluginPackager::pack` zips only `server/migrations`, `frontend`, `lang`, `docs`, `sidecar` (`installer.rs:1066`); add `public` so the `.dlpkg` carries the images.
- **Tests to port:** `crates/dlabs-plugin-host/tests/installer_test.rs`: new `pack_includes_public_storefront_images`, asserting each `storefront` path is in the archive.
- **Depends on:** S4.1, S4.2 (DMarket storefront assets and blob routes, [40-dmarket.md](40-dmarket.md)).
- **Verify:** `cargo test -p dlabs-plugin-host --test installer_test`; `cargo run -p dlabs-server -- package pack plugins/DSpec`, then `package inspect` the result.

#### Notes
- D13 makes fr-35 audits unreachable between Rust nodes. Owner decision: re-add `dcode.audit_repo` on `crates/dlabs-agent`, or keep the DSpec audit honestly `unavailable`.
- Kernel UI tasks (S1.1, S1.2) must land before S7.3, S8.1 and S8.2; otherwise those apply-clean files fail to build on missing `@dlabsos/ui` exports.
- `plugins/DSpec/frontend/dist` is committed; rebuild after S6.1-S6.4 and keep the nfr-13 scan out of `dist/`.
