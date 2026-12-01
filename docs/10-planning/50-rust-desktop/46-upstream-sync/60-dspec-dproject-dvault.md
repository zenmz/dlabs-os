# Upstream sync: DSpec, DProject, DVault and storefront assets (S6-S9)

Port the newest upstream commits of the DSpec, DProject and DVault repos, plus the storefront icon/banner assets each package now declares for DMarket. Each package is its own git repo under `plugins/`; commit there. Rules, ranges and priority: [README](README.md).

Ranges: DSpec `e219056..origin/main`, DProject `20a53d6..origin/main`, DVault `4e23713..origin/main`. Apply status below was checked per file with `git -C plugins/X diff <base> origin/main -- <file> > /tmp/p.diff && git -C plugins/X apply --check /tmp/p.diff`. All PHP files (`Agent/`, `Http/`, `Support/`, `Fold/`, `Console/`, `Mcp/`, `lang/*.php`, `routes.php`, `Tests/Feature/*.php`) do not exist in the Rust repos, so they are ported by hand.

Upstream PHP is only in git objects; paths written `/tmp/upstream-sync/X/...` below refer to an extracted tree. Create it first: `mkdir -p /tmp/upstream-sync/X && git -C plugins/X archive origin/main | tar -x -C /tmp/upstream-sync/X` (X = DSpec, DProject, DVault).

### S6.0 DSpec base parity (re-open P5.7)
- **Status:** done, with one honest exception (S6.2, blocked by D13). The last stubs are now real: `apply_template` builds all four industry packages (`src/templates.json`, `src/templates.rs`; catalog with real `docs_count`), returned files are a pipeline (PDF/JPEG/PNG sniffed, sealed through the host `secrets` key, named by sha256, served with the sniffed type, listed in `dspec_returned_files`), a manual signature accepts the scan as multipart, and signatures/bundles cover real versions (`src/bundle.rs`: `dspec.bundle/1` over sorted `doc|version|sha`, each item verified against the stored revision, client hash refused when it does not match, items persisted in `dspec_bundle_items`). ERD is real (DBML from `dspec_erd_tables`). Tests: `templates_bundles_and_returned_scans_are_real_artifacts`, `fold_version_moves_only_through_rebuild_and_catch_up_reconciles`.
- **Was:** partial. Done: generators + ✨ gate (S6.1), documents (status/choose/restore), links (backlinks, broken,
  targets), drift, tags + changelog, members (update/remove/reset), proposals (accept/reject with state gates), audits
  (list/decide/stop with state gates), markdown import + preview, repo status from git, and honest 503s where the fold
  is missing — DSpec `0b4edce`, plus `3fb0353` for the gate.
- **Also done** (DSpec `f9c88eb`): meeting items, transcript + preview, promotion, signoff; invites (join/decline with
  409 on a closed one); plants and tracker; attachments and blobs (byte-identical roundtrip, stored under `data`);
  exports (sources, markdown rendering, presets, creation); signoff requests, manual signatures, withdrawal, sign
  preview; reading notifications; trace and SRS view from the real documents.
- **Still stubbed:** `apply_template` beyond creating one document, the ERD generator, the returned-files pipeline,
  bundle signing over real blobs, the steward/writer/fold itself, and the S6.2-S6.4 audit flow.
- **Fixed on the way:** the project tag came from the uid's fixed prefix, so a second project could never be created;
  the project's checkout path now goes to `dspec_local_projects`, which is where repo status reads it. The workplan marks P5.7 as done, but `plugins/DSpec/src/routes.rs` is mostly stubs. `src/lib.rs` declares only `crypto`, `db_repo`, `mcp`, `models` and `routes`, so `src/support/` and `src/crypto_wip/` are not compiled. `Tests/` has only `dspec_parity_test.rs`.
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
- **Status:** done. DSpec `3fb0353`: `src/ai_gate.rs` (machine → project → role, then `decide()`'s table with its own
  test), the three gated generators with template fallbacks and upstream's response keys, `discard_if_revoked()`,
  `errors.ai_revoked` in both locales, and the manifest's host `permissions`. Core `1ca14b8`: the `core.ai-enabled`
  hostcall, because a guest's settings map is a startup snapshot.
- **Verified live:** creator + machine on + project on → `ai_blocked: null`; stranger → `role`; project revoked →
  `project`; machine off → `machine`. Generation itself falls back to the template (`ai_generated: false`) while the
  Claude CLI's session is expired.
- **Remaining from S6.1:** the frontend's `generator.aiBlocked.*` labels are already in the upstream files; the
  GenerateSrs dialog still draws the old stub response shape, which S6.4's frontend pass covers.


### S6.2 DSpec "Start audit" with a DCode picker (fr-35), scope validation, fail-closed identity
- **Status:** done for what D13 allows, honest otherwise. D13 removed `dcode.audit_repo` from the Rust DCode card, so this node never has an audit agent: `GET /audits/candidates` answers `{candidates: [], blocked: "unavailable"}`, `POST /audits` answers 422 `dspec::api.write_rejected` without writing a run (malformed `requirements` is a 422 validation first), and the new `dspec.audit_request` mesh handler returns `{status:"unavailable",reason:"unavailable"}` instead of pretending. The audit dialog, `api.js` and lang came in with the clean upstream patch and render the blocked state rather than a Start button.
  - **Remaining (blocked by D13/U5.3):** candidates from peer cards and a local DCode capability, requirement-scope validation against the documents, peer dispatch and the `package_gate`/`private`/`expired`/`repo_unlinked` reasons.
  - **Tests:** `Tests/audit_request_test.rs` (candidates shape, refused start writes no run, malformed requirements, mesh refusal, 404 on both routes); DSpec suite 17 pass; frontend rebuild clean.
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
- **Status:** done for this projection model. `src/fold.rs` owns `dspec_fold_meta`: a plain fold (`POST /projects/:id/steward/run`) refuses a stored version below `VERSION` with `dspec.errors.rebuild_required` and leaves it untouched, an aborted-rebuild note is reported and kept, and only `rebuild` moves the version; a pending migration (`migrations_pending`) makes the rebuild answer `dspec.errors.migrations_pending` instead of writing half a projection. `POST /sync` and `start-from-tip` call `ensure_current`, so the first sync of a fresh project writes version 2 with a deterministic hash over the entity projection. `src/audit.rs` is the guest job `catch-up` (manifest daemon replaced by `jobs[]`, every 15 minutes): it closes non-terminal `dspec_audit_runs` inside the async window with `summary_of(state, reason)` and reports the count, idempotently. Test: `fold_version_moves_only_through_rebuild_and_catch_up_reconciles` (200 → 409 → 409 → 200 → reconciled 1 → 0).
- **Divergence:** this port is not event-sourced end to end yet: the hash covers the entity rows this package writes, and reconcile closes local rows instead of calling an agent registry (D13 removed `dcode.audit_repo`, and shared-project audits stay `unavailable` by decision). `dspec_fold_meta` exists only as a table (`0001_baseline.sql:263-268`, `fold_version`, `rebuild_reason`). The manifest daemon (`plugins/DSpec/manifest.json:38-55`) runs `["dspec","catch-up"]`, which no Rust binary provides.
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
- **Status:** done. `.docx` import; the nfr-13 guard (`plugins/DSpec/Tests/design_system_test.rs`, six ACs + a non-vacuity test); the GenerateSrs dialog now carries `ai_blocked` and the project window toasts `generator.aiBlocked.*`; `README`, `docs/10-model-data` (RebuildRequired) and `docs/50-ai` (server gate + catch-up reconcile) match the code; `frontend/dist` rebuilt and the guard still passes. The frontend keeps its Rust-trimmed dialogs, so upstream diffs are deliberately not apply-clean.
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
- **Status:** done. DProject `aff832f`: `dproject_write` (which answered `{ok, action}` without writing) is deleted with
  its manifest entry; applying a proposal performs the stored write and marks it `failed` with a reason when the action
  has no writer; no tool falls back to "the first project" any more, and `create_task` requires `module_id`.
- **Also done:** core `a507fb3` gives packages a way to taint the calling chat (`"__taint": true` in their result; the
  core marks it and strips the marker, and arguments cannot smuggle it), and DProject `929f4bb` adds the three read
  tools annotated read-only/peer-data-aware, with taint read from `_meta` instead of the model's own argument.
- **Also done:** core `2a60de9` carries the chat's scope (`{provider, ref, label}`, already stored on the AiChat
  session) into `_meta["dlabs/chat_scope"]`, and DProject `7af5a1f` prefers it over the argument, refusing a
  `module_id`/`task_id` that belongs to another project — before writing and before proposing. AiChat's
  `GET /:session/state` answers `scope` for it.
- **Shared projects (2026-12-01):** `dproject_list_projects` takes `include_shared` and, without it, only
  counts mirrored/member projects (`shared_not_listed`); each row carries `shared`. Reading a shared project
  (`dproject_read_project`) or its tasks (`dproject_list_tasks`) adds `"__taint": true`, so the core marks the chat and
  every later write becomes a proposal; a clean project read never taints. Shared detection is `origin_endpoint_id` or a
  `dproject_memberships` row, the same rule the write path already used. Tests: `Tests/read_tools_test.rs`.
  **S7.2's turn-end refresh** is done (see S7.2).
- **Upstream account:** `95a33fb`.


### S7.2 DProject refresh after AI Chat turns, plus docs
- **Status:** done. `onAssistantTurnEnd` in `plugins/DProject/frontend/lib/windowBus.js`, wired into `HubWindow.svelte` and `ProjectWindow.svelte`; the Rust AiChat already dispatches `dlabsos:assistant-turn-end` at both reply ends. Test: `node --test frontend/lib/__tests__/windowBus.test.js` (6 pass). README and the panel SRS gained the AC.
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
- **Status:** done. `plugins/DProject/src/reminders.rs` is the guest job `due-reminders`; the manifest declares it in `jobs[]` with `{"cron": "0 8 * * *", "timezone": "local"}`, and the PHP daemon plus `"php"` in `capabilities.process` are gone. Live: a queued `dproject.due-reminders` row ran the guest and wrote `dproject_due_reminders`.
- **Upstream:** `Console/Commands/DProjectNotifyDueCommand.php` (not in the range): tasks with an assignee, a due date within `Workload::DUE_SOON_DAYS` or past, not `done`, in non-mirror projects; skip people without `p2p_endpoint_id` or with `notify_due` off; dedupe on `dproject_due_reminders` (kind `soon`/`overdue`, due date); `Notifier::notifyDue`; `--dry-run`.
- **Covered by tests:** `plugins/DProject/Tests/due_reminders_test.rs`: soon and overdue both remind; far due date not; done not; second run no duplicate; moving the due date re-arms; dry run sends and records nothing; switch off leaves no record; no p2p contact leaves no record; mirror projects do not remind.
- **Verify:** `cargo test --manifest-path plugins/DProject/Cargo.toml --test due_reminders_test`; `crates/dlabs-http/tests/package_job_schedule_test.rs` and `crates/dlabs-jobs/tests/scheduler_test.rs` for the schedule itself.

### S7.5 DProject notification inbox
- **Status:** done. `plugins/DProject/src/notices.rs` is the `p2p.inbound` handler: the five kinds (`task_assigned`, `task_due`, `task_rescheduled`, `plan_revised`, `task_commented`) are stored idempotently by mailbox id (migration `0004` adds the unique index), `GET /p2p/notices` answers the queue newest-first, and `DELETE /p2p/notices/:id` drains one by mailbox id or row id. A frame with another app, an unknown kind, or no title is ignored. Test: `notices_from_the_mailbox_are_kept_listed_and_drained`.
- **Upstream:** `Listeners/DProjectMailboxListener.php`, `Listeners/DProjectSyncMailboxListener.php` (not in the range).
- **Rust target:** `plugins/DProject/src/lib.rs` (`.event("p2p.inbound", …)`), a notices writer, `routes.rs` (`list_notices`, `delete_notice`).
- **Change:** store an incoming frame in `dproject_notices` with its kind and payload, answer it from `/p2p/notices`, and mark it read; a wire in [`45-notifications.md`](../../../00-reference/50-workspace/45-notifications.md) shows it when a workspace tab is open.
- **Depends on:** S7.4 (the sender exists).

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
  - **Verified (2026-12-01):** the committed `server/backend.wasm` was stale and `dvault_plugin_test` failed at setup with `core-unavailable`; the rebuilt wasm plus a fixture that grants the manifest's `core` permission and wires `HostCore` (the real `core.machine-id` provider) make all 3 HTTP tests pass again. The plugin builds (`build-package-frontend`), and the dev app shows the locked vault screen; the three panes could not be opened because the owner's vault needs its passphrase.
- **Upstream:** `0717e64`: `frontend/components/{EntryDetail,EntryForm,EntryList,IncomingList}.svelte`, `frontend/lang/{en,id}.json`.
- **Rust target:** the same files under `plugins/DVault/frontend/`.
- **Change:** all apply clean; no backend change.
- **Tests to port:** -
- **Depends on:** S8.1, S1.2
- **Verify:** `pnpm build:package plugins/DVault`; `cargo test -p dlabs-http --test dvault_plugin_test` (regression only).

### S9.1 Storefront images and manifest `storefront` metadata (DSpec, DProject, DVault)
- **Status:** done. DSpec `3ba8bc4`, DProject `9fa7f90`, DVault `ba34f8f`: the images from each `origin/main` plus the upstream `storefront` block (DSpec: banner + screenshot; DProject/DVault: screenshots, as upstream declares). The packer carries `public/` and the installer test asserts every declared path is inside the `.dlpkg` and on disk after install.
  - **Re-verified (2026-12-01):** `dlabs-server package pack` for DSpec/DProject/DVault carries every image (3/4/3 files under `public/images/`), and `pack_includes_public_storefront_images` passes with the archive-and-install assertions.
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
