# Upstream sync: DCode (S5)

Port the newest DCode upstream commits: multi-provider tasks (Claude, Antigravity, Codex), the DCode AI chat panel and orchestrator, skills, PathGuard case folding, and the editor/terminal UI. DCode is its own git repo at `plugins/DCode`; its upstream Go and Python daemons map to the Rust guest and `crates/dlabs-agent`. Rules, ranges and priority: [README](README.md).

### S5.1 Task provider column and agent routes (backend)
- **Status:** done. Migration `0003_add_provider_to_dcode_tasks.sql`; `provider`/`provider_session_id` on the model;
  `PATCH /tasks/:task` validates and locks the provider while running and drops both sessions on any change;
  `claim` is a `todo→running` CAS with a fresh UUID and a nulled provider session; `POST /agent/tasks/:task/provider-session`
  checks the session/provider pair (409 `Stale agent session.`); `answer-feedback` is fresh (`todo`) or resumes its context.
  Tests: `a_task_picks_its_provider_and_the_worker_holds_the_session`. Rust has no `provider` column: `plugins/DCode/server/migrations/0001_baseline.sql:36-66` and `0002_*` only. `agent_claim` only sets `running` (`plugins/DCode/src/routes_tasks.rs:335-340`). `tasks_answer_feedback` always sets `running` (`routes_tasks.rs:89-104`). There is no `/agent/tasks/:task/provider-session` route (`src/routes.rs:88-101`).
- **Upstream:** 7a0959f. Files: `database/migrations/2026_11_26_140000_add_provider_to_dcode_tasks_table.php`, `Http/Controllers/TaskController.php` (update, answerFeedback, retry, present), `Http/Controllers/AgentController.php` (claim, providerSession), `Models/DCodeTask.php` (fillable), `routes.php`, `lang/{en,id}/tasks.php`, `Tests/Feature/TaskProviderTest.php`.
- **Rust target:** `plugins/DCode/server/migrations/0003_add_provider_to_dcode_tasks.sql` (new), `src/models.rs`, `src/db_repo.rs`, `src/routes_tasks.rs`, `src/routes.rs`, `lang/{en,id}.json`.
- **Change:**
  - Migration: `ALTER TABLE dcode_tasks ADD COLUMN provider TEXT NOT NULL DEFAULT 'claude'; ALTER TABLE dcode_tasks ADD COLUMN provider_session_id TEXT;`
  - `DCodeTask` gets `provider` (default `claude`) and `provider_session_id`. The task JSON carries `provider`.
  - `PATCH /tasks/:task`:
    - `provider` is nullable and must be one of `claude|agy|codex`, otherwise 422. Null means `claude`.
    - If the provider changes while `status=running`, return 422 `{message: t("dcode::tasks.provider_locked_running")}`.
    - Any other change sets `provider_session_id=NULL` and `agent_session_id=NULL`.
    - Upstream wraps the response as `{task:{…}}`; Rust returns the bare task. Check the frontend before aligning.
  - `POST /agent/tasks/:task/claim`:
    - Compare-and-swap `todo→running`, with a new UUID `agent_session_id`, `provider_session_id=NULL`, `claimed_at`/`started_at` set to now, and `feedback_answer=NULL`.
    - If the task is not `todo`, return 409 `Task sudah diambil / bukan status todo.`
    - The response holds `task.provider`.
    - Every reset path also nulls `provider_session_id`: dependency race, invalid project path, worktree failure, and `POST /tasks/:task/retry` (upstream retry nulls the session fields and returns `is_configured ? todo : backlog`).
  - New `POST /agent/tasks/:task/provider-session` with body `{agent_session_id, provider, provider_session_id≤191}`, all required:
    - 409 `Stale agent session.` when `agent_session_id` or `provider` differs from the row.
    - Otherwise store `provider_session_id` and return 200 `{ok:true}`.
    - Upstream returns 401 without the agent token. [INFERENCE] the Rust `agent/*` routes show no token check; verify this.
  - `POST /tasks/:task/answer-feedback`:
    - 422 unless `status=feedback`.
    - "Fresh" means `feedback_context` is `running` (or null) and `agent_session_id` is null. A fresh answer sets `status=todo`, stores the answer, and clears question, context and `last_error`.
    - Otherwise `status=feedback_context` (or `running`), store the answer, clear the question.
  - i18n:
    - `dcode::tasks.provider_locked_running`. en: "The agent CLI cannot change while the task is running. Cancel it or wait for it to stop." id: "CLI agen tidak bisa diganti selagi task berjalan. Batalkan atau tunggu sampai berhenti."
- **Tests to port:** `Tests/Feature/TaskProviderTest.php` → `crates/dlabs-http/tests/dproject_and_dcode_test.rs` (live WASM + SQLite). Four cases:
  - The provider is validated, and a change drops the old session.
  - `provider-session` returns 409 for a stale session and for a wrong provider, and 200 stores the handle.
  - A new claim nulls `provider_session_id`.
  - The provider is locked while running; a change at a gate nulls both sessions, and answering then gives `todo`.
- **Depends on:** -
- **Verify:**
  - `cargo test --manifest-path plugins/DCode/Cargo.toml`
  - `CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path plugins/DCode/Cargo.toml`, then copy the `.wasm` to `plugins/DCode/server/backend.wasm`
  - `cargo test -p dlabs-http --test dproject_and_dcode_test`

### S5.2 Task runs on Claude, agy or Codex; worker heartbeat providers
- **Status:** done for the worker's rules and heartbeat; a live CLI turn was not exercised here.
  - `crates/dlabs-agent/src/tasks.rs` holds the provider-agnostic loop (`run_once`): unknown provider fails,
    a provider that cannot run is skipped, claim CAS skips a race, the handle is reported to `provider-session`,
    a lost resume retries once with the upstream prefix, and an error turn completes `failed` with the ≤500-char auto summary.
    Heartbeat: `providers:{claude,agy,codex}`, Codex needs `<codex_home>/auth.json`, `no_cli` only when none can run.
  - The worker binary is `apps/dcode-worker` (plugin-owned composition: it speaks HTTP to the DCode API and the agent
    runtime, so no core crate depends on a package). Env: `DLABS_CORE_API`, `DLABS_AGENT_API`, `DLABS_DCODE_POLL_SECS`.
    It is not auto-started by a manifest daemon yet.
  - DCode `POST/GET /agent/heartbeat` (+ migration `0004_agent_heartbeats.sql`) stores the providers map and state.
  - Not ported yet: the per-task loopback MCP tools (`local_mcp.py`) and cancel-by-state interrupt/close;
    the worker passes the task prompt without `mcp_servers`, and the agent runtime has no cancel endpoint. Rust has no DCode task worker: nothing calls `/agent/runnable-tasks` (grep over `crates/`, `apps/`). `agent_release_orphans` returns `released:0` (`routes_tasks.rs:331`). No heartbeat exists. `docs/10-planning/50-rust-desktop/41-workplan-packages.md:24,80` says the workers "move onto the core agent runtime", but that was never built.
- **Upstream:**
  - 7a0959f: `daemon/dcode-agent/worker.py` (`task_drivers`, `_run_driver_turn`), `local_mcp.py` (new; four task tools over loopback HTTP MCP), `api_client.py` (`provider_session`), `tests/test_worker_providers.py`.
  - 3eb70ea: `heartbeat.py` (`providers` map; `no_cli` only when no provider can run), `scheduler.py:30` (`provider_availability`, Claude-only skip), `Support/AgentHeartbeat.php`, `Tests/Feature/AgentHeartbeatTest.php` (`test_no_cli_only_when_no_provider_is_available`).
  - 39cfbed: pins `mcp<2`.
- **Rust target:** whichever worker ports `dcode-agent`. Building blocks that already exist:
  - `crates/dlabs-agent/src/api.rs:62-86`: `POST /v1/sessions/{id}/messages` accepts `provider`, `resume_handle`, `mcp_servers`, `cwd`, `tools`, `append_prompt`, and returns `resume_handle`.
  - `crates/dlabs-agent/src/provider/{agy,codex}.rs`.
  - Task tools must be added to `plugins/DCode/src/mcp.rs`, which today only has `dcode_repo` … `dcode_update_task`.
- **Change:** rules the worker must follow.
  - A task with provider other than `claude` runs through the provider driver with `tools=[Read,Write,Edit,Bash,Glob,Grep]` and `mcp_servers={dcode: HTTP MCP}`. That server exposes `update_task_status(status,message)`, `request_feedback(question)`, `send_message(to_task_id,message)` and `check_inbox()`, bound to this task id (copy the descriptions from `local_mcp.py`).
  - `resume_handle=provider_session_id`. After open and after the turn, report a new handle to `provider-session` (S5.1).
  - A failed resume prefixes the prompt with "(The previous conversation of this task could not be restored. Read the task history before acting.)".
  - Cancel follows `GET /agent/tasks/:task/state`. Interrupt, wait 30 s, then close.
  - An unknown provider fails with `Provider X is not known to this daemon.` A turn that errors without reporting completes as `failed` with `(auto: turn berakhir dengan error tanpa laporan status: <≤500 chars>)`.
  - Polling skips a Claude task when the Claude CLI is missing.
  - The heartbeat reports `providers:{claude,agy,codex: can_run}`. Codex can run only when `<codex_home>/auth.json` exists. The state is `no_cli` only when no provider can run.
  - 39cfbed is n/a: there is no Python `mcp` dependency in Rust.
- **Tests to port:** `test_worker_providers.py` and `test_heartbeat.py` → tests of the new worker. `AgentHeartbeatTest::test_no_cli_only_when_no_provider_is_available` → the same tests.
- **Depends on:** S5.1, plus a decision on the worker's home. [INFERENCE] The worker must not live in core: CLAUDE.md says core has zero dependency on plugins.
- **Verify:** the new worker's crate tests, plus `cargo test -p dlabs-agent`.

### S5.3 Terminal config and PWD (done, on the core's own PTY server)
- **Status:** done. Core `772f511`: both apps start `dlabs_core::start_pty_service` (it had no caller outside its test),
  its origin list names the core's port, and the plugin host publishes `kernel.pty = {host, port, token}` as a
  host-owned setting. DCode `64aefc7`: `/terminal/config` answers that endpoint, and the editor column has a bottom
  terminal panel (Cmd/Ctrl+J or the status bar).
- **PWD:** the browser passes `cwd` to `/ws`, so the session starts in the project folder — verified: the PTY session
  reports `cwd=/Users/zen/Dlabs/DApps/core`.
- **Not ported, and not needed:** termd's `/agent` socket. The AI chat streams from `crates/dlabs-agent` instead (owner
  decision, see 47-plugin-ports).
- **Watch:** in the production profile the embedded PTY binds `ports.pty` (3031), the same port the legacy `termd`
  daemon uses. One of them must move before both run on the same machine.

### S5.4 AI orchestrator: a lead delegating to parallel workers (termd)
- **Status:** done. Core `b0202d0` (the round loop, delegate contract and parallel workers on the provider runtime), DCode `fc57fbe` (`/ai/run` answers the orchestrator, the panel posts to `/v1/orchestrate`). Live runs stop at the Claude CLI's expired OAuth session.
- **Cancel (2026-12-01):** the SSE response owns a `CancellationToken` (`CancelOnDrop` in `api.rs`); dropping the stream — the panel's `AbortController` on Stop — cancels the lead turn, every running worker and the round loop. `run_claude` forwards it to the session's per-turn cancel so the CLI child dies; provider-pool turns stop awaiting and are reported `task_done ok=false`. Test: `cancelling_kills_the_workers_and_the_round_loop`.
- **Test location note:** the orchestrator lives in `crates/dlabs-agent/src/orchestrator.rs` (not `crates/dlabs-pty`), so its tests are the module's unit tests: `cargo test -p dlabs-agent orchestrator::`.
- **Upstream:** a50f7eb: `daemon/dcode/orchestrator.go` (new), `orchestrator_test.go`, and `runAgent` dispatch on `engine=="orchestrator"`.
- **Rust target:** `crates/dlabs-pty/src/orchestrator.rs` (new), called from `agent.rs`.
- **Change:**
  - Constants: 5 rounds max, 1-6 tasks per round, 4 running in parallel, result tail 6000 runes, block opener ```` ```dcode-delegate ````. Member engines: claude, codex, antigravity, opencode, openai.
  - Validation errors: a missing lead or bad engine gives `orchestrator needs a lead with one of the engines …`. No workers gives `orchestrator needs at least one worker`. A worker with an empty id or bad engine gives `invalid worker "<id>" (engine "<e>")`.
  - The lead prompt is `orchestrationInstructions(workers)` (copy the text verbatim), then `"\n\nUser request:\n"` and the prompt. History goes to round 1 only. An OpenAI lead continues its message list across rounds.
  - Parse the **last** delegate block:
    - No block means the lead's answer is final.
    - A bad block re-prompts `Delegation error: <err>. Fix the block or answer without it.` Errors: not closed, invalid JSON, 1-6 tasks, unknown worker, empty task.
    - A block at round ≥5 gives a final lead turn `Delegation limit reached. Give the final answer now without a dcode-delegate block.`
  - Delegation:
    - Emit `delegate{round,tasks[{id:"tN",worker,label,task}]}`. Workers run fresh sessions with `workerPrompt(worker_preamble, task)`.
    - Worker events are tagged `task`, and their `session` events are dropped. Each worker ends with `task_done{task,ok}`.
    - Results go back to the lead as `<result task="tN" worker="wK" ok="true|false">…</result>` blocks, then "Delegate again or give the final answer to the user."
  - The `done` frame carries the lead session, or empty when the lead is OpenAI.
- **Tests to port:** `orchestrator_test.go` → `crates/dlabs-pty/tests/orchestrator_test.rs`. Cases: TestParseDelegate, OrchestratorFullRun, DelegationErrorAndLimit, CancelKillsWorkers, TaskTaggedFrames. Use fake CLIs written as shell scripts in a tempdir.
- **Depends on:** S5.3.
- **Verify:** `cargo test -p dlabs-pty --test orchestrator_test`

### S5.5 DCode AI settings, engines, models and run-config routes (guest)
- **Status:** done for settings, engines, models and run config. Done in DCode `bef5292`: `src/routes_ai.rs` serves `GET/PUT /ai`, `GET /ai/models` and `POST /ai/run`; settings live in package KV `dcode.ai`; `frontend/lib/agentStream.js` adapts the core SSE stream.
  - Config update: the pure `normalize`/`apply_update` pair implements the upstream rules (engine list, ≤200-char models, trimmed/stripped http(s) base URL ≤500, key keep/clear/`secrets::encrypt`, ≤500 trimmed unique OpenAI models, orchestrator method/lead/workers with ≤6 workers). Tests: `plugins/DCode/Tests/ai_test.rs` (11 cases).
  - Engines: availability and reasons come from the agent runtime's `/healthz` per provider, so the Codex login note (`CODEX_HOME`, `codex login`) surfaces in the picker and in the `/ai/run` 422; the chat stream still serves Claude only and says so.
  - Models: OpenAI lists its saved models, or `source=endpoint` calls `{base}/models` with the decrypted Bearer key (422 `dcode::ai.models_failed`, `dcode::ai.openai_unconfigured`); CLI catalogues cache for 600 s in KV.
  - i18n: `dcode::ai.{engine_missing,engine_needs_login,openai_unconfigured,models_failed,skill_unknown,orchestrator_lead_unavailable,orchestrator_no_workers}` in `lang/{en,id}.json`.
  - Route tests: `ai_settings_round_trip_and_validation_through_the_guest` in `crates/dlabs-http/tests/dproject_and_dcode_test.rs`.
  - **Provider chat (2026-12-01):** the engine picker now reflects the agent runtime per provider, and `agentStream.js` sends a non-Claude engine to the blocking `/v1/sessions/{id}/messages` call, emits the reply as one text block and keeps the provider's `resume_handle` as the session (so the next message continues the CLI session). Antigravity was verified live: reply, resumed follow-up and a `dcode-task` proposal card the owner applied. Claude still streams over SSE; Codex works when installed/logged in; OpenAI chat is not implemented.
- **Upstream:**
  - 2107a76 and a50f7eb: `Http/Controllers/AiController.php`, `Support/Ai/AiSettings.php`, `AiEngines.php`, `AiModels.php`, `routes.php` (`/ai`, `/ai/models`, `/ai/run`), `lang/{en,id}/ai.php`, `Tests/Feature/AiControllerTest.php`.
  - 3eb70ea: Codex needs its own login.
- **Rust target:** `plugins/DCode/src/ai.rs` (new: settings, engines, models), `src/routes.rs`, `lang/{en,id}.json`. Core: `crates/dlabs-core/src/services/ai_config_service.rs` and `crates/dlabs-http/src/ai_routes.rs`, to feed the guest engine paths.
- **Change:**
  - `GET /ai` returns:
    - `settings`: `{engine, models{claude,codex,antigravity,opencode,openai}, openai{base_url,has_key,models[]}, orchestrator{enabled,method,lead{engine,model},workers[]}}`
    - `engines`: `[{id,label,kind:"cli"|"api",available,path}]`, ordered claude, codex, antigravity, opencode, openai, with labels "Claude Code", "Codex", "Antigravity CLI", "OpenCode", "OpenAI-compatible".
    - `orchestrator`: `{available,reason}`
  - `PUT /ai`: partial update with the upstream validation rules.
    - `engine` must be in the engine list. `models.<id>` ≤200 chars.
    - `openai.base_url` is nullable, ≤500, and must be an `http`/`https` URL; trim it and strip a trailing `/`.
    - `openai.api_key`: null or `""` clears it, absent keeps it; store it with `secrets::encrypt`.
    - `openai.models`: ≤500 entries, trimmed, unique, no empty entries.
    - `orchestrator.method` in claude, codex, antigravity, multi.
    - `orchestrator.lead.engine` is required when a lead is sent. Workers: ≤6, each needs `engine`.
  - Persist the settings in package `kv` under key `dcode.ai`. The SDK `settings` capability is read-only.
  - Load rules:
    - An unknown stored engine falls back to `claude` (`test_stored_gemini_settings…`).
    - The default `base_url` is `https://api.openai.com/v1`.
    - The orchestrator defaults to disabled, method claude, lead `{claude,""}`.
    - A single-vendor method pins the lead and every worker to that engine with model `""`.
    - Workers are deduplicated by `engine\0model`, at most 6.
    - An undecryptable key counts as unset.
  - `GET /ai/models?engine=&source=endpoint`:
    - For openai, return the saved list. With `source=endpoint`, call `GET {base}/models` (10 s, Bearer) and return sorted unique ids. Failures return 422 `dcode::ai.models_failed`; an empty base URL returns 422 `dcode::ai.openai_unconfigured`.
    - CLI engines return `[{id,label}]` reported by the CLI only, with no hardcoded fallback. Cache non-empty results for 600 s (`kv::set` with ttl).
  - `POST /ai/run`:
    - Without the orchestrator, return `{engine,bin,model,openai|null,env{CODEX_HOME?},preamble}`, or 422 `{message: reason}`.
    - With the orchestrator enabled, return `{engine:"orchestrator",bin:null,model:"",openai:null,env:{},preamble,lead:{…runConfig,label},workers:[{id:"wN",…runConfig,label}],worker_preamble}`.
    - Workers that are unavailable are left out, and their ids stay positional.
    - Member labels look like `Codex · default`.
  - Availability:
    - openai: base URL set.
    - codex: binary found **and** `<codex_home>/auth.json` exists.
    - other engines: binary found.
    - Reasons: `engine_missing`, `engine_needs_login` (with `:home`), `orchestrator_lead_unavailable`, `orchestrator_no_workers`.
  - Core feeds (missing in Rust):
    - `codex_home`: `DLABS_CODEX_HOME`, else `~/.codex-dlabsos`, as in upstream core `AiConfigService::codexHome` (`core-ori/core/app/Services/AiConfigService.php:327`).
    - A `needs_own_login` reason.
    - An opencode binary lookup (`dlabs_agent::provider::binaries::resolve("opencode",None)`).
    - opencode models via `opencode models`.
    - Claude, agy and Codex models already exist in `crates/dlabs-agent` (`driver/claude_cli.rs:444` initialize probe, `provider/agy.rs:430`, `provider/codex.rs:255`).
    - Antigravity maps to provider `agy`.
  - i18n `dcode::ai.*`: `engine_missing`, `engine_needs_login`, `openai_unconfigured`, `models_failed`, `skill_unknown`, `orchestrator_lead_unavailable`, `orchestrator_no_workers`. Copy en and id text from `lang/{en,id}/ai.php` at `origin/main`.
- **Tests to port:** `AiControllerTest.php` (25 cases) splits two ways:
  - Pure normalization (settings round trip, pinning, deduplication, key keep/clear) → unit tests in `plugins/DCode/src/ai.rs`.
  - Routes (show shape, 422 validation, openai run with the decrypted key, OpenAI `/models` against a stub server, Codex run needs its own login and gets `CODEX_HOME`, orchestrator availability and run shape) → `crates/dlabs-http/tests/dproject_and_dcode_test.rs`.
- **Depends on:** S5.6 (`preamble`), S2.4, S2.5 (Codex under its own `CODEX_HOME`, `needs_own_login`).
- **Verify:**
  - `cargo test --manifest-path plugins/DCode/Cargo.toml`
  - the WASM build above
  - `cargo test -p dlabs-http --test dproject_and_dcode_test`
  - `cargo test -p dlabs-core`

### S5.6 DCode AI skills: catalogue, `/` menu, always-on preamble, shipping `skills/**`
- **Status:** done. DCode `36602ac`: `build.rs` embeds `skills/**` (frontmatter parsed, supporting documents inlined), `/ai/skills` lists the `once` skills for the `/` menu, and `/ai/run` answers the preamble — caveman and ponytail always, the picked ones unless the session resumes.
  - Tests (2026-12-01): the parser and directory scan moved to `src/skills_parse.rs`, shared by `build.rs` and `Tests/skills_test.rs` (tempdir rules, every shipped skill parses, menu is `once`-only and sorted, always-on order and resume skip, XML-escaping including `'`). Route cases: `ai_skills_menu_and_unknown_picks_through_the_guest` (menu shape, 422 `dcode::ai.skill_unknown` for an unknown or `always` id, 422 `invalid_skills` over 10 picks).
  - `/`-pick validation now runs before the runtime lookup, so a bad pick is a 422 even when the agent runtime is down.
  - Deviation kept: skills travel embedded (supporting documents inlined) instead of an absolute package-folder path, because the guest has no package file scope; `DLABS_PACKAGE_DIR` and the `files` scope were not added.
- **Upstream:** fa3d5ec: `Support/Ai/AiSkills.php`, `AiController::skills`/`run`, `skills/**` (19 skill folders plus `THIRD_PARTY_LICENSES.md`; `execute-plan/scripts/*` and `subagent-dev/scripts/*` are executables), `Tests/Feature/AiSkillsTest.php`.
- **Rust target:** `plugins/DCode/skills/**` (copied), `plugins/DCode/src/skills.rs` (new), `src/routes.rs`, `crates/dlabs-plugin-host/src/installer.rs:1069`, `crates/dlabs-plugin-host/src/state.rs:222` (new scope), `plugins/DCode/manifest.json` (`files` permission).
- **Change:**
  - Copy the folder: `git -C plugins/DCode archive origin/main skills | tar -x -C plugins/DCode`.
  - Shipping. [INFERENCE] design; the skills must stay real files because the preamble tells the CLI an absolute folder path.
    - Add `"skills"` to the pack list, and preserve the exec bit of the scripts in the zip.
    - Add a read-only `package` file scope that resolves to the installed package directory.
    - Expose the absolute directory to the guest through WASI env `DLABS_PACKAGE_DIR`, set next to `DLABS_PLATFORM_NS` in `PluginCtx::with_capabilities`.
  - Parse rules (skip invalid entries silently):
    - The folder id must match `^[a-z0-9-]+$`.
    - The file must match `\A---\R(.*?)\R---(?:\R(.*))?\z` (dotall).
    - YAML (`serde_yaml` is already a dependency) with `name == id`, `mode` in once or always, `description` a string, and optional `args` a string.
    - The body is trimmed.
  - `GET /ai/skills` returns `{skills:[{id,description}]}`: only `once` skills, sorted by id.
  - `POST /ai/run` validation:
    - `skills` holds at most 10 items. Each needs `id` (string ≤100) and may have `args` (≤100, nullable). `resume` is a bool.
    - An unknown id, or an `always` skill, returns 422 `errors.skills` = `dcode::ai.skill_unknown`.
  - Preamble:
    - Always-on skills are included when `engine=="openai" || !resume`.
    - Exact text: `"The following DCode skills apply to this request. Follow their instructions.\n\n"` followed by blocks joined by `"\n\n"`. Each block is `<skill name="ID" args="ESC">\nSkill folder: <abs> (relative paths in these instructions resolve there)\n\n<body>\n</skill>`.
    - `always` skills come first, sorted by id. `args` is XML-escaped (`& < > " '`). No items gives `""`.
    - `worker_preamble` is the preamble of no requested skills, with always-on skills included.
- **Tests to port:** `AiSkillsTest.php` → `src/skills.rs` unit tests with a tempdir, plus route cases in `dproject_and_dcode_test.rs`. Cases:
  - The menu lists only `once` skills and skips invalid ones.
  - Always-on skills come before requested ones (exact string).
  - Always-on skills are skipped only on a CLI resume.
  - Unknown skill or bad input returns 422.
  - Every shipped skill parses, and only caveman and ponytail are always on (reads `plugins/DCode/skills`).
- **Depends on:** S5.5.
- **Verify:** `cargo test --manifest-path plugins/DCode/Cargo.toml`, `cargo test -p dlabs-plugin-host --test installer_test`, `cargo test -p dlabs-http --test dproject_and_dcode_test`.

### S5.7 DCode frontend: AI panel, settings, bottom terminal panel, project switcher, VS Code colours, editor zoom
- **Status:** done except a live reply. `AiPanel.svelte` + `AiSettingsDialog.svelte` stream from the core agent runtime through `frontend/lib/agentStream.js`; engine availability is honest (Claude only, because the SSE stream serves the Claude CLI alone).
  - **AI is an inspector panel** (2026-12-01): App mounts `AiPanel` into `ctx.window.inspector`, so it survives layout switches; the AI activity button and ⌘⇧P command toggle it. The `ai` layout and its state entry are gone.
  - **Tasks context:** `TasksLayout` publishes `{focus, reload, open}` through `onTaskContext` while it is on screen (and `null` on destroy); App forwards it as `aiContext.tasks`, so the panel plans against the open task and can open/refresh tasks. Its toolbar and `TaskPage` use `aiOpen`/`onOpenAi`.
  - **VS Code colours:** the kernel `CodeEditor` gained `syntaxTheme="vscode"`, whose highlight style resolves `--dc-syn-*` with kernel fallbacks; `FileViewer` carries the upstream light/dark palette and `lib/vscodeTheme.js` holds `languageFor()` (php/js/ts/json/yaml/markdown/mermaid/dbml). This keeps one CodeMirror instance: passing extensions built in the plugin bundle would be a second copy with unusable facets.
  - **Verified visually** in the dev app: the panel opens over Mission Control and stays open across a layout switch; the Tasks input shows the task context; `.mjs` tokens render `#6a9955` comments, `#c586c0` keywords/control and `#ce9178` strings. `pnpm test:js` 1223 pass; `pnpm build` and the plugin build are clean.
  - **Remaining:** a real reply is blocked in this environment by the Claude CLI's expired OAuth session.
- **Upstream:** 2107a76, fa3d5ec, a50f7eb, 5cb1f87, e304093, and 7a0959f (`TaskPage.svelte` provider picker).
- **Rust target:** `plugins/DCode/frontend/**`
- **Change:**
  - **Copy new:**
    - `frontend/components/AiPanel.svelte` (opens `ws://{host}:{port}/agent?token=`, calls `aiRun({skills,resume})`, loads `aiSkills()`)
    - `frontend/components/AiSettingsDialog.svelte`
    - `frontend/lib/vscodeTheme.js`
    - Use `git -C plugins/DCode show origin/main:<path>`.
  - **Apply clean** (`git -C plugins/DCode diff 58ba7c1 origin/main -- <file> | git -C plugins/DCode apply`): `frontend/App.svelte`, `frontend/api.js` (adds `aiGet`, `aiSave`, `aiEngineModels`, `aiRun`, `aiSkills`), `frontend/components/FileViewer.svelte`, `frontend/components/TaskPage.svelte`, `frontend/layouts/ExplorerLayout.svelte`, `frontend/lang/{en,id}.json`.
  - Run `--check` over the whole `frontend/` range diff to catch any other file (for example `layouts/TerminalLayout.svelte` for e304093's "stays mounted while the panel is closed"). Anything that fails `--check` needs a manual merge.
  - Upstream e304093 has no backend change: `ProjectStateController` is untouched, so the Explorer fallback for a saved `terminal` layout is frontend-only.
- **Tests to port:** none new in the range (`frontend/lib/__tests__` unchanged).
- **Depends on:** S5.3 (terminal config, `/agent`), S5.5, S5.6, S5.1 (provider field).
- **Verify:** `pnpm build`, then open DCode in the workspace and check the AI panel, the settings dialog, the bottom terminal panel and the zoom controls (`qa-verification-engineer`).

### S5.7a The Explorer lists the open project (done)

- **Status:** done. Core `a5f45cb` (host `project:<id>` scope, typed listing), DCode `b8e0b93` (`/files` in
  upstream's `{path, entries}` shape, project-relative paths).
- **Why it was broken:** the routes asked for the `projects` scope, one sandbox directory; `resolve_scoped_path` strips
  the root, so an absolute project path resolved to a child that never existed.
- **Shape of the fix:** `project:<id>` is resolved against the calling package's own `projects` registry (the rows its
  routes already read), granted by one `{"scope":"project"}` manifest entry. A package reaches only folders it
  registered itself; a missing folder answers `unknown project: <id>`.
- **Follow-up (not blocking):** DCode keeps its own `projects` copy in `packages/dcode/data.sqlite` while the core has
  a `projects` table of its own; one registry would be better. Recorded, not done.

### S5.8 Storefront images and manifest metadata
- **Status:** done. DCode `c0ea22f` copies `public/images/{banner.jpg,icon.jpg,preview.svg}` from `origin/main` and declares `storefront.banner` + `storefront.screenshots`; the packer now carries `public/` (`installer.rs`), and `GET /api/plugins/<slug>/public/images/<name>` serves it from an install (DMarket redirects bundled `assets/:filename` there). Test: `pack_includes_public_storefront_images`. The upstream PHP extractor is not ported: a store declares blob ids in `assets` instead.
- **Upstream:** c680d42, c4a9467: `public/images/{banner.jpg,icon.jpg,preview.svg}` and `manifest.json` → `"storefront":{"banner":"public/images/banner.jpg","screenshots":["public/images/preview.svg"]}`.
- **Rust target:** `plugins/DCode/manifest.json`, `plugins/DCode/public/images/*`, `crates/dlabs-plugin-host/src/installer.rs:1069` (add `"public"`).
- **Change:**
  - `git -C plugins/DCode archive origin/main public | tar -x -C plugins/DCode`.
  - Add only the `storefront` block. Keep the Rust `version` 1.2.0, the `agent_mesh` and `server` blocks, and do not take the upstream `daemon`/`daemons` blocks.
  - Pack `public/`.
- **Tests to port:** `installer_test`: a packed `.dlpkg` contains `public/images/banner.jpg`.
- **Depends on:** S4.1, S4.2 (DMarket storefront assets and image routes) for the images to show.
- **Verify:** `cargo test -p dlabs-plugin-host --test installer_test`, `cargo run -p dlabs-server -- package pack plugins/DCode`.

### S5.9 Developer workflow (done)
- **Status:** done for the Rust port. Core `901dd55` (files interface gains `create-dir` and `rename`), DCode `d8c3de8`:
  `GET /files/find` with upstream's ranking, `POST /files/create|rename|delete`, the ported `QuickOpenDialog` and
  `CommandPaletteDialog` on ⌘P / ⌘⇧P, and the palette's command list.
- **Verified:** ⌘P lists the project, ⌘⇧P lists the commands, and "New Folder in Project Root" creates one that the
  Explorer then draws.
- **Also done:** in-file search (`/files/search`, `git grep` with a file-scan fallback) with the sidebar's Search
  mode and ⌘⇧F; Explorer header and per-row actions; git stash (`/git/stashes|stash|stash/{pop,apply,drop}`) with its
  toolbar button and palette command — DCode `54c71e9` and the stash commit.
- **Task review done** (DCode `ba5a607`): `GET /tasks/{id}/diff`, `POST /tasks/{id}/merge`, a real
  `worktree/remove`, the task page's Review diff / Merge branch panel, and the live activity line. `GET /tasks` answers
  `{tasks: [...]}` again, so the Tasks layout is no longer empty.
- **Remaining from `a28c8a6`:** nothing functional; the daemon-side scheduler changes (`scheduler.py`, `worker.py`)
  belong to the Python agent, which this port does not carry.
- **Quick open fixed (2026-12-01):** `/files/find` walked at most 5000 entries, so in this repo it never reached `plugins/`;
  it now lists tracked files with `git ls-files`, adds each nested package repo (`plugins/<name>/.git`, ignored by the
  outer repo), and caches the merged index in KV for an hour. A cached query answers in ~0.1 s and ranks
  `plugins/DCode/src/git.rs` first for `git.rs`. Tests: `split_git_files` filtering and the exact/prefix/substring/path
  ranking order.
- **Upstream account:** `a28c8a6`.

### S5.10 Git page: inline diff of the selected change, branch switch menu, Git Graph toggle
- **Status:** done. DCode `src/git.rs`: `branches` uses `%(HEAD)%1f%(refname:short)%1f%(refname)%1f%(symref)`, drops symrefs and marks `refs/remotes/*` with `remote`; checkout of a remote short name creates a tracking branch (`-b <name> --track <remote>/<name>`). `status` now answers the shape the Git page reads (`branch/upstream/ahead/behind/changes[{path,index,work,staged,untracked,orig_path}]`) — before this it answered `files`, so the page always said "No changes".
  - Frontend: the Git page shows the selected change's inline diff (untracked: every line added), with a header (status, +/- counts, Open/Stage/Unstage/Discard); the selection survives stage/unstage and the first change is selected; clicking a change stays on the page and working-tree diff tabs are gone. The branch name is a switch menu (local branches, then remotes without a local twin). The main pane toggles between Changes and Git Graph, remembered as `ui_prefs.git_graph_open`.
  - Also fixed: the project state route answers the state itself (Laravel wrapped it in `{state}`), so layout, tabs and `ui_prefs` now restore at all; `persistState` waits until the prefs are loaded.
  - Tests: `Tests/git_test.rs` (branch parsing/symrefs/remote flag, tracking decision, status kinds and ahead/behind). Verified in the dev app: untracked diff, stage keeps the selection, branch menu, graph toggle survives a reload, zoom controls stay on the Git page.
- **Upstream:** fb50088.
  - `GET /git/branches` formats `%(HEAD)%1f%(refname:short)%1f%(refname)%1f%(symref)`, drops symrefs (`origin/HEAD`), and adds `remote: true` for `refs/remotes/*`. Checking out a remote branch by its short name creates a tracking branch.
  - Frontend: the Git layout shows the selected change's diff (removed red, added green, untracked all green); the first change is selected and stays selected across stage/unstage; a per-change header with status, staged state, +/- counts, open, stage/unstage, discard; clicking a change no longer jumps to the Explorer; working-tree diff tabs are gone (commit diffs stay tabs); the branch name is a switch menu (local, then remote without a local twin); Git Graph opens from a toggle saved in `ui_prefs.git_graph_open`.
- **Rust target:** `plugins/DCode/src/git.rs` (`branches`, checkout of a remote short name), `routes_git.rs`, `frontend/{App.svelte,components/{DiffView,SourceControl}.svelte,layouts/{GitLayout,ExplorerLayout}.svelte}`, `frontend/lang/{en,id}.json`. `ui_prefs` already round-trips through the project state routes; check `routes_state.rs` keeps unknown keys.
- **Change:** apply clean `DiffView.svelte`; manual merge `App.svelte`, `SourceControl.svelte`, `GitLayout.svelte`, `ExplorerLayout.svelte`, lang (the Rust frontend still lacks the S5.7 and S5.9 files these build on).
- **Tests to port:** `GitControllerTest::test_branches_membedakan_lokal_dan_remote_dan_checkout_remote_membuat_branch_pelacak` (local vs remote, `origin/HEAD` dropped, checkout of a remote creates a tracking branch) as a `plugins/DCode` test over a temp repo with a bare remote.
- **Depends on:** S5.9 (git routes and `SourceControl`), S5.7.
- **Verify:** `cargo test --manifest-path plugins/DCode/Cargo.toml`, wasm rebuild, `node scripts/build-package-frontend.mjs plugins/DCode`. Manual: open the Git page on a repo with a remote; select, stage and discard a change; switch to a remote-only branch.

### S5.11 Zoom controls stay in the status bar while a project is open
- **Status:** done (with S5.10). The zoom entries show whenever a project is open, not only with a file tab; verified on the Git page with no file tab (`100%` plus the −/+ buttons).
- **Upstream:** fb52b10 (`frontend/App.svelte`, 7 lines): the zoom controls showed only with a file tab active, so they vanished on the welcome screen and the Git page.
- **Rust target:** `plugins/DCode/frontend/App.svelte`.
- **Change:** manual merge into the `App.svelte` that S5.7, S5.9 and S5.10 produce; take it with S5.10.
- **Tests to port:** -
- **Depends on:** S5.7 (editor zoom).
- **Verify:** `pnpm build`. Manual: with a project open and no file tab, the zoom controls are in the status bar and scale the Git diff.

### S5.12 Orchestrator: the lead only coordinates; failed tasks go to another worker; broken blocks do not cost rounds
- **Status:** done. The lead only coordinates (upstream's instructions), failed tasks are handed back with `ok="false"` and the error text, and a malformed delegate block is corrected before it costs a round.
  - **Round accounting fixed (2026-12-01):** the 5-round limit was only checked for malformed blocks, so well-formed delegations could loop past it; a valid block at round 5 now gets the final `Delegation limit reached` turn. A broken block gets 2 fixes of its own (was 3), and fixes never consume rounds.
  - **Tests** (in `crates/dlabs-agent/src/orchestrator.rs`, not `dlabs-pty`): a fixed block runs round 1; the third broken block makes the lead answer without one; one broken block plus six delegations runs exactly 5 worker rounds before the limit; the instructions forbid the lead from changing the project and require failed tasks back. Only the lead is scripted in the fake runner, so a worker turn cannot eat a lead reply.
- **Upstream:** 9c98443 (lead instructions), d953679 (round accounting).
  - The lead may read and check results but must not edit files or run commands that change anything; every change goes to a worker.
  - A result with `ok="false"` is not done: the lead hands it out again next round, preferably to another worker, and never closes the job while a needed task is still failed. The final answer says which worker did what, or which task is still failed when the rounds run out.
  - Only rounds that run workers count toward the 5-round limit. A broken block (cut JSON, unknown worker, 0 or more than 6 tasks) gets up to 2 fixes in a row of its own, then the lead must answer without a block.
- **Rust target:** `crates/dlabs-pty/src/orchestrator.rs` (S5.4).
- **Change:** take `orchestrationInstructions` verbatim from `daemon/dcode/orchestrator.go` at `d953679`; implement the fix counter separately from the round counter.
- **Tests to port:** `TestOrchestratorInvalidBlockGetsFixesNotRounds`, `TestOrchestratorLimitCountsOnlyRoundsThatRun`, and the updated cases of `orchestrator_test.go` at `d953679`, into `crates/dlabs-pty/tests/orchestrator_test.rs`.
- **Depends on:** S5.4.
- **Verify:** `cargo test -p dlabs-pty --test orchestrator_test`.

### S5.13 Tasks redesign; DCode AI plans tasks in Tasks; per-project chat history; who answered
- **Status:** done for the Rust port; verified live with Antigravity (Claude's OAuth session is still expired on this machine).
  - **Tasks redesign:** header search plus four summary cards (Needs you / Running / Queued / Done) that filter list and kanban; the list groups by status; `TaskRow.svelte` (status icon, question/error/description, agent CLI + model, persona, branch, dependency wait, relative time) is shared by list and kanban. `/tasks` now marks `is_blocked` from unfinished dependencies.
  - **DCode AI owns Tasks:** the Tasks layout opens the AI panel (S5.7) and publishes its queue. `/ai/run` (and the orchestrator lead only) appends `src/ai_task_context.rs`: own tasks listed with ids and the open one marked, peer/DProject-shared tasks only counted, unknown or pathless project refused (422 `dcode::ai.tasks_unavailable`), resumed sessions still get it. The prompt teaches one ```dcode-task``` block; the panel turns replies into create/update cards the owner applies through the normal endpoints.
  - **Removed:** `TaskAssistant.svelte` and the five assistant MCP tools (`dcode_create_task`, `dcode_update_task`, `dcode_list_files`, `dcode_read_file`, `dcode_search_code`); only `dcode_repo` and `dcode_activity` remain (parity test updated).
  - **Also verified:** per-project chat history (20 chats, engine sessions resumed, Tasks chat fresh) and the who-answered line and collapsible OpenAI settings section were already present; `marking ready` now refuses text the owner has not seen (`expected_title`/`expected_description`, 422 `dcode::tasks.ready_stale`).
  - **Live (Antigravity):** chat reply `PONG7`, a resumed follow-up that recalled it, the "Antigravity CLI · Default model" who-answered line, and a proposal card (New task → Create task) that created the task; the smoke task was deleted after the check.
  - **Tests:** `Tests/ai_test.rs` (task-context rules), `marking_ready_refuses_text_the_owner_has_not_seen` in `dproject_and_dcode_test.rs`, JS 15 pass (chatHistory/taskProposals/taskView), DCode 37 pass. Verified visually: summary cards filter, grouped rows show provider and relative time, the AI panel opens with the Tasks chip. Rust still ships the kernel-style Tasks assistant: `frontend/components/TaskAssistant.svelte` (imported by `layouts/TasksLayout.svelte`) and the MCP tools `dcode_create_task`, `dcode_update_task`, `dcode_list_files`, `dcode_read_file`, `dcode_search_code` in `src/mcp.rs`.
- **Upstream:** 0755088.
  - Tasks page: header with search, four summary cards that filter (Needs you, Running, Queued, Done), list grouped by status; `TaskRow.svelte` shows status icon, question/error/description, agent CLI + model, persona, branch, dependency wait and relative time; kanban uses the same card.
  - DCode AI replaces the Tasks assistant: Tasks opens the AI panel; `/ai/run` takes `tasks: {project_id, focus}` and adds the task-queue context (`Support/Ai/AiTaskContext.php`). Peer and shared-project task text is only counted, never sent to the CLI. The agent proposes ```` ```dcode-task ```` blocks; the panel shows them as cards the owner applies (Create task / Apply / Apply all) through the normal task endpoints.
  - Removed: `TaskAssistant.svelte`, `TaskAssistantScope`, `RepoFiles`, the abstract `AssistantRepoTool`, and the five MCP tools above. `RepoActivityTool` (`repo_activity`) stays for the mesh.
  - Chat history per project: New chat files the open chat (with its engine sessions) into History, which reopens it and resumes the CLI session; at most 20, oldest dropped. The Tasks chat is separate and starts fresh each time Tasks opens.
  - Every reply shows who answered: engine · model, or the orchestrator lead, whether it delegated, and to which workers. AI settings: the OpenAI-compatible connection is a titled, collapsible section naming who uses it.
- **Rust target:** `plugins/DCode/src/mcp.rs` (delete the five tools and their tests; keep `dcode_repo` and `dcode_activity` unless a check shows they belong to the removed assistant), the `/ai/run` handler of S5.5 (task context), a new `src/support/ai_task_context.rs`, `frontend/**` (`TaskRow.svelte`, `lib/{chatHistory,taskProposals,taskView}.js`, `layouts/TasksLayout.svelte`, `components/{AiPanel,AiSettingsDialog,TaskPage}.svelte`, `App.svelte`, lang).
- **Change:**
  - copy new: `TaskRow.svelte`, `lib/chatHistory.js`, `lib/taskProposals.js` and their tests; apply clean: `layouts/TasksLayout.svelte`, `lib/taskView.js` and its test; manual merge: `App.svelte`, `TaskPage.svelte`, `ExplorerLayout.svelte`, lang; `AiPanel.svelte` and `AiSettingsDialog.svelte` arrive with S5.7, so take them at `d953679` there.
  - delete `TaskAssistant.svelte` once nothing imports it.
  - Task context rules: own tasks listed with ids and proposal instructions; peer tasks counted, never listed or described; an unknown or pathless project is refused; resumed sessions still get the context; in an orchestrator run only the lead gets it; tasks of a shared DProject project count as member text.
- **Tests to port:** `AiTaskContextTest.php` (the seven rules above), `TaskOriginTest.php` (`marking_ready_refuses_text_the_owner_has_not_seen`, `pushed_work_is_born_like_any_task_and_tracker_edits_need_review`, `saving_a_dproject_task_without_a_module_keeps_its_link`), and the JS tests `chatHistory.test.js`, `taskProposals.test.js`, `taskView.test.js`. Delete the Rust counterparts of `TaskAssistantTest.php`.
- **Depends on:** S5.5 (`/ai/run`), S5.7 (AI panel), S5.4/S5.12 (who answered for the orchestrator), S5.1 (task provider fields).
- **Verify:** `cargo test --manifest-path plugins/DCode/Cargo.toml`, `node --test plugins/DCode/frontend/lib/__tests__/*.test.js`, wasm rebuild, `cargo test -p dlabs-http --test dproject_and_dcode_test`. Manual: Tasks → AI proposes a task card → Create task adds it to the queue.

## Notes
- **Read upstream from the DCode repo, not the Laravel checkout.** The only Laravel checkout with DCode is `../core-gte/core/plugins/DCode`, and it is being edited live. Use `git -C plugins/DCode show|diff 58ba7c1 origin/main` (`origin/main` = `d953679`; S5.1-S5.9 were scanned at `9c3221c`, S5.10-S5.13 at `9c3221c..d953679`).
- **0b47296 PathGuard case: done.** Evidence: `plugins/DCode/src/path_guard.rs:144` (`path_key`), `:176` (`respell_under_root`), `:190` (`resolve_within`, exact spelling wins), and tests at `:322`, `:335`, `:343`, `:355`. Workplan U5.2 records it. The upstream case "an exact root wins over an earlier root spelled in another case" is covered by the code, but not by its own test. One optional test could be added.
- **Not applicable in Rust:**
  - 39cfbed (Python `mcp<2` pin).
  - The Go/Python daemon blocks in the manifest.
  - `AuditRunnerController` routes, which stay `503` per D13.
- **New migrations must be added to the integration test.** `crates/dlabs-http/tests/dproject_and_dcode_test.rs:110` applies only DCode `0001_baseline.sql`. Add `0002` and the new `0003` there, or the provider tests run against a missing column.
- **The Rust DCode agent routes are stubs.** Claim has no compare-and-swap or session id, and orphan release returns 0. S5.1 ports only what the provider rules need; the full `AgentController` parity is a pre-existing gap.
- **`terminal_config` is a pre-existing break.** Every terminal and the new AI panel depend on it returning `{available,host,port,token}`. Do S5.3's config part before S5.7.
- **Core rules** (CLAUDE.md): core must not depend on DCode. Engine detection that needs the filesystem (`auth.json`, binaries) belongs in core services or dlabs-agent, exposed to the guest over `core_request`. The guest never stats host paths directly.