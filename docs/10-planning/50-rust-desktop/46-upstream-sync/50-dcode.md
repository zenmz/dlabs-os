# Upstream sync: DCode (S5)

Port the newest DCode upstream commits: multi-provider tasks (Claude, Antigravity, Codex), the DCode AI chat panel and orchestrator, skills, PathGuard case folding, and the editor/terminal UI. DCode is its own git repo at `plugins/DCode`; its upstream Go and Python daemons map to the Rust guest and `crates/dlabs-agent`. Rules, ranges and priority: [README](README.md).

### S5.1 Task provider column and agent routes (backend)
- **Status:** todo. Rust has no `provider` column: `plugins/DCode/server/migrations/0001_baseline.sql:36-66` and `0002_*` only. `agent_claim` only sets `running` (`plugins/DCode/src/routes_tasks.rs:335-340`). `tasks_answer_feedback` always sets `running` (`routes_tasks.rs:89-104`). There is no `/agent/tasks/:task/provider-session` route (`src/routes.rs:88-101`).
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
- **Status:** todo, blocked. Rust has no DCode task worker: nothing calls `/agent/runnable-tasks` (grep over `crates/`, `apps/`). `agent_release_orphans` returns `released:0` (`routes_tasks.rs:331`). No heartbeat exists. `docs/10-planning/50-rust-desktop/41-workplan-packages.md:24,80` says the workers "move onto the core agent runtime", but that was never built.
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

### S5.3 termd `/agent` socket in dlabs-pty (CLI engines, OpenAI loop, PWD) and terminal config
- **Status:** superseded for the AI path (owner decision, see [47-plugin-ports](../47-plugin-ports/README.md#execution-order-for-the-remaining-upstream-commits)): the AI panel streams from the core agent runtime (`crates/dlabs-agent`, already started by `dlabs_core::agent::start_agent_service` on `ports.ai_chat`), which guests find through `core.agent-base-url` (core `4863523`). Still todo: the terminal config shape and `PWD` below, which the bottom terminal (S5.7) needs.
  - `crates/dlabs-pty/src/server.rs:459-462` only routes `/healthz`, `/sessions`, `/sessions/{id}/close` and `/ws`.
  - `plugins/DCode/src/routes_state.rs` `terminal_config` returns `{backend:"core",shell}`, but `frontend/components/Terminal.svelte:46-57` and the new AiPanel need `{available,host,port,token}`.
  - No `PWD` is set anywhere.
- **Upstream:**
  - 2107a76: `daemon/dcode/agent.go` (new, ~1200 lines), `main.go:83` (`mux.HandleFunc("/agent", …)`), `agent_unix.go`/`agent_windows.go` (process-group kill), `agent_test.go`.
  - 4e15124: `agent.go:1204-1215` `childEnv`, test `TestRunCLIChildPWDIsTheProjectFolder`.
  - Reference for terminal config: `Http/Controllers/TerminalController.php`.
- **Rust target:** `crates/dlabs-pty/src/agent.rs` (new), `crates/dlabs-pty/src/server.rs` (route), `crates/dlabs-pty/Cargo.toml` (`reqwest` moves to normal deps), `plugins/DCode/src/routes_state.rs::terminal_config`, plus a core source for port and token (`crates/dlabs-core/src/pty.rs` writes `<data_dir>/daemons/dcode/token`).
- **Change:**
  - WS route `GET /agent?token=…` with the same origin and token check as `/ws`, and a 16 MiB read limit.
    - The first frame is `{type:"start",engine,bin,cwd,prompt,model,session,env{},openai{base_url,api_key,model},history[{role,content}],lead,workers,worker_preamble}`. Any other first frame gets `error("first frame must be a start message")` then `done`.
    - The client may send `{type:"cancel"}`. The run always ends with `done{session,cancelled}`.
  - Frames emitted (exact JSON fields, from `MarshalJSON`):
    - `session{id}`, deduplicated.
    - `text{text,delta,task?}`
    - `tool{id,name,detail≤200 runes,task?}`
    - `tool_result{id,ok,output≤2000 runes,name?,detail?,task?}`
    - `error{message,task?}`
    - `delegate{round,tasks[]}` and `task_done{task,ok}` (orchestrator, S5.4)
    - `done{session,cancelled}`
  - A missing or non-directory `cwd` gives `error("cwd is not an existing directory: …")`.
  - CLI argv per engine (port `agentArgs` exactly):
    - claude: `-p P --output-format stream-json --verbose --dangerously-skip-permissions [--model M] [--resume S]`
    - codex: `exec --json --dangerously-bypass-approvals-and-sandbox --skip-git-repo-check [-m M] [resume S] P`
    - antigravity: `--output-format stream-json --dangerously-skip-permissions [--model M] [--conversation S] -p P`
    - opencode: `run --format json [-m M] [--session S] P`
    - An empty `bin` gives `error("bin is required for engine X")`.
  - Port the line normalizers `normalizeClaude`, `normalizeCodex`, `normalizeAntigravity` (also parses plain `error: …` lines) and `normalizeOpencode`, plus `toolDetail` (`agent.go:456-780`).
  - Child environment: inherited env plus `NO_COLOR=1`, `TERM=dumb`, then client env whose keys match `^[A-Z_][A-Z0-9_]*$`, then `PWD=<cwd>` **last** (4e15124). Use the same env for `run_command`.
  - Process handling:
    - Run the child in its own process group. Cancel sends SIGTERM to the group, waits 3 s, then SIGKILL. On Windows, kill the tree.
    - Keep the last 16 KiB of stderr. A non-zero exit emits the stderr tail (≤2000 runes), or else `exit status N` if no error was seen.
  - OpenAI-compatible engine:
    - `POST {base}/chat/completions` with `Bearer` when a key is set, 300 s timeout, at most 30 rounds, then `error("stopped after 30 tool rounds")`.
    - System prompt: "You are a coding agent working in the project directory <root>. … Be concise." plus `history` (user and assistant only).
    - Tools: `list_dir`, `read_file` (≤256 KB), `write_file`, `edit_file` (exactly one occurrence), `run_command` (120 s, 20 KiB). All are confined to the realpath of `cwd` (`confinePath`).
    - HTTP errors become `HTTP <code>: <body tail>`.
  - `terminal_config` returns `{available: token!="", host:"127.0.0.1", port: config.ports.pty, token}`. [INFERENCE] The guest cannot read `<data_dir>/daemons/dcode/token` with its scopes (`data/storage/projects/home`, `crates/dlabs-plugin-host/src/state.rs:222-260`). Add a loopback core route the guest calls through `mesh::core_request`. Keep FR-18 AC-4: no token without a local Origin.
- **Tests to port:** `daemon/dcode/agent_test.go` → `crates/dlabs-pty/tests/agent_test.rs`. Cases:
  - NormalizeClaudeVerifiedSample, ClaudeTools
  - Antigravity sample and errors
  - Codex, Opencode
  - EventJSONShapes, AgentArgs
  - ConfinePathRejectsEscapes, Tools
  - OpenAILoop and OpenAIHTTPError (local axum stub)
  - RunCLIExitError, RunCLIAntigravityPlainError
  - RunCLIChildPWDIsTheProjectFolder
  - AgentWebSocketCancel
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-pty --test agent_test`, `cargo test -p dlabs-pty --test pty_service_test`.

### S5.4 AI orchestrator: a lead delegating to parallel workers (termd)
- **Status:** todo. No orchestrator exists in Rust.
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
- **Status:** partial. Done in DCode `bef5292`: `src/routes_ai.rs` serves `GET/PUT /ai`, `GET /ai/models` (proxy of the core agent's `/v1/models?provider=`) and `POST /ai/run` (answers `{engine, model, session, base_url}`; the orchestrator answers 503 until S5.4); settings live in package KV `dcode.ai`; `frontend/lib/agentStream.js` adapts the core SSE stream. **Remaining:** the Codex login note (3eb70ea), `lang/{en,id}` keys for the AI errors, and the `AiControllerTest.php` cases as Rust tests in `plugins/DCode/src/`.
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
- **Status:** todo. Rust has no `skills/` folder and no `/ai/skills` route. `installer.rs:1069` packs only `server/migrations`, `frontend`, `lang`, `docs` and `sidecar`.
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
- **Status:** partial (DCode `cd53a51`): `AiPanel.svelte` + `AiSettingsDialog.svelte` ported and mounted as an `AI chat` layout, streaming from the core agent runtime through `frontend/lib/agentStream.js`; engine availability is honest (Claude only, because the SSE stream serves the Claude CLI alone). Editor zoom landed in DCode `b1281bf` (kernel re-measure) and the next commit. **Remaining:** the bottom terminal panel (needs the S5.3 terminal config + PWD), the Tasks layout context, and a real reply — blocked in this environment by the Claude CLI's expired OAuth session.. `AiPanel.svelte`, `AiSettingsDialog.svelte` and `lib/vscodeTheme.js` are absent from `plugins/DCode/frontend`.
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

### S5.7a The Explorer cannot list a project folder (found while verifying S5.7)

- **Status:** todo, blocks S5.9 and any file tab.
- **Symptom:** `GET /api/plugins/dcode/files?path=/Users/zen/Dlabs/DApps/core` answers `{"items": []}`, so the Explorer is empty and no file can be opened.
- **Cause:** `plugins/DCode/src/routes_files.rs` asks the `files` capability for scope `projects`, which the host resolves to `Services::projects_dir`, one configured directory. `resolve_scoped_path` strips the leading root, so an absolute project path becomes a child of that directory that does not exist.
- **Decision needed:** how a plugin may read a project folder it was given (a per-project allowlist on the host, a `project` scope keyed by project id, or a host-issued token). DCode, DSpec and DVault all need it.
- **Verify:** Explorer lists `Cargo.toml`, `docs/` … for the open project; opening a file shows it and the zoom controls appear in the status bar.

### S5.8 Storefront images and manifest metadata
- **Status:** todo.
  - `plugins/DCode/manifest.json` has no `storefront` block, and `plugins/DCode/public/` does not exist.
  - The Rust packer skips `public/` (`installer.rs:1069`).
  - No Rust consumer exists (no `storefront` or `banner` match in `plugins/DMarket/src` or `crates/`).
  - Upstream consumer: `core-ori/core/plugins/DMarket/Catalog/StorefrontAssetExtractor.php`.
- **Upstream:** c680d42, c4a9467: `public/images/{banner.jpg,icon.jpg,preview.svg}` and `manifest.json` → `"storefront":{"banner":"public/images/banner.jpg","screenshots":["public/images/preview.svg"]}`.
- **Rust target:** `plugins/DCode/manifest.json`, `plugins/DCode/public/images/*`, `crates/dlabs-plugin-host/src/installer.rs:1069` (add `"public"`).
- **Change:**
  - `git -C plugins/DCode archive origin/main public | tar -x -C plugins/DCode`.
  - Add only the `storefront` block. Keep the Rust `version` 1.2.0, the `agent_mesh` and `server` blocks, and do not take the upstream `daemon`/`daemons` blocks.
  - Pack `public/`.
- **Tests to port:** `installer_test`: a packed `.dlpkg` contains `public/images/banner.jpg`.
- **Depends on:** S4.1, S4.2 (DMarket storefront assets and image routes) for the images to show.
- **Verify:** `cargo test -p dlabs-plugin-host --test installer_test`, `cargo run -p dlabs-server -- package pack plugins/DCode`.

### S5.9 Developer workflow: quick open, search, explorer CRUD, git stash, task review, command palette, live activity
- **Status:** todo. Upstream `a28c8a6` (merge `9c3221c`, 19 files, about 2k lines): `FileController.php` (+334), `GitController.php` (+94), `TaskController.php` (+114), `routes.php` (+12), `Tests/Feature/DeveloperWorkflowTest.php` (+153), `daemon/dcode-agent/{worker,scheduler}.py`, frontend `App.svelte` (+326), `CommandPaletteDialog.svelte` (+113), `QuickOpenDialog.svelte` (+151), `ExplorerLayout.svelte` (+325), `TaskPage.svelte` (+159), `SourceControl.svelte`, `AiPanel.svelte`, `api.js`, `lang`.
- **Rust target:** `plugins/DCode/src/routes_files.rs` (find/search/create/rename/delete), `routes_git.rs` (stash), `routes_tasks.rs` (diff/merge/review), `routes.rs` (route table), `frontend/**`, `lang/*.json`; the worker and scheduler changes belong to S5.2's Rust worker.
- **Change:** list every new route from `plugins/DCode/routes.php` at `9c3221c` with method, path and response; port each into the matching `routes_*` module with the same status codes; apply-clean the new frontend files (`CommandPaletteDialog`, `QuickOpenDialog`, `SourceControl`) and manual-merge `App.svelte`, `ExplorerLayout.svelte`, `TaskPage.svelte`.
- **Tests to port:** `DeveloperWorkflowTest.php` cases (search, CRUD guardrails, stash, diff/merge) → `crates/dlabs-http/tests/dproject_and_dcode_test.rs`.
- **Depends on:** S5.1 (task columns), S5.7 (frontend shell).
- **Verify:** `cargo test --manifest-path plugins/DCode/Cargo.toml`, wasm rebuild, `cargo test -p dlabs-http --test dproject_and_dcode_test`.

### S5.10 Git page: inline diff of the selected change, branch switch menu, Git Graph toggle
- **Status:** todo. Rust `src/git.rs::branches` runs `git branch -a --format=%(refname:short)%00%(HEAD)`, so it cannot tell `origin/x` from a local `feat/x` and lists `origin/HEAD` as a branch.
- **Upstream:** fb50088.
  - `GET /git/branches` formats `%(HEAD)%1f%(refname:short)%1f%(refname)%1f%(symref)`, drops symrefs (`origin/HEAD`), and adds `remote: true` for `refs/remotes/*`. Checking out a remote branch by its short name creates a tracking branch.
  - Frontend: the Git layout shows the selected change's diff (removed red, added green, untracked all green); the first change is selected and stays selected across stage/unstage; a per-change header with status, staged state, +/- counts, open, stage/unstage, discard; clicking a change no longer jumps to the Explorer; working-tree diff tabs are gone (commit diffs stay tabs); the branch name is a switch menu (local, then remote without a local twin); Git Graph opens from a toggle saved in `ui_prefs.git_graph_open`.
- **Rust target:** `plugins/DCode/src/git.rs` (`branches`, checkout of a remote short name), `routes_git.rs`, `frontend/{App.svelte,components/{DiffView,SourceControl}.svelte,layouts/{GitLayout,ExplorerLayout}.svelte}`, `frontend/lang/{en,id}.json`. `ui_prefs` already round-trips through the project state routes; check `routes_state.rs` keeps unknown keys.
- **Change:** apply clean `DiffView.svelte`; manual merge `App.svelte`, `SourceControl.svelte`, `GitLayout.svelte`, `ExplorerLayout.svelte`, lang (the Rust frontend still lacks the S5.7 and S5.9 files these build on).
- **Tests to port:** `GitControllerTest::test_branches_membedakan_lokal_dan_remote_dan_checkout_remote_membuat_branch_pelacak` (local vs remote, `origin/HEAD` dropped, checkout of a remote creates a tracking branch) as a `plugins/DCode` test over a temp repo with a bare remote.
- **Depends on:** S5.9 (git routes and `SourceControl`), S5.7.
- **Verify:** `cargo test --manifest-path plugins/DCode/Cargo.toml`, wasm rebuild, `node scripts/build-package-frontend.mjs plugins/DCode`. Manual: open the Git page on a repo with a remote; select, stage and discard a change; switch to a remote-only branch.

### S5.11 Zoom controls stay in the status bar while a project is open
- **Status:** todo.
- **Upstream:** fb52b10 (`frontend/App.svelte`, 7 lines): the zoom controls showed only with a file tab active, so they vanished on the welcome screen and the Git page.
- **Rust target:** `plugins/DCode/frontend/App.svelte`.
- **Change:** manual merge into the `App.svelte` that S5.7, S5.9 and S5.10 produce; take it with S5.10.
- **Tests to port:** -
- **Depends on:** S5.7 (editor zoom).
- **Verify:** `pnpm build`. Manual: with a project open and no file tab, the zoom controls are in the status bar and scale the Git diff.

### S5.12 Orchestrator: the lead only coordinates; failed tasks go to another worker; broken blocks do not cost rounds
- **Status:** todo. Amends S5.4, which is not ported yet; port S5.4 at `d953679` so these rules are there from the start.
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
- **Status:** todo. Rust still ships the kernel-style Tasks assistant: `frontend/components/TaskAssistant.svelte` (imported by `layouts/TasksLayout.svelte`) and the MCP tools `dcode_create_task`, `dcode_update_task`, `dcode_list_files`, `dcode_read_file`, `dcode_search_code` in `src/mcp.rs`.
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