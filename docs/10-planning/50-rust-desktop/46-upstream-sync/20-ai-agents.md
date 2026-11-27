# Upstream sync: AiChat turns and agent providers (S2)

Port the AiChat background turns and the Codex-only-under-its-own-CODEX_HOME rule into crates/dlabs-agent, the AiChat guest and the core services. Rules, ranges and priority: [README](README.md).

### S2.1 aichatd owner-turn registry and routes (dlabs-agent)
- **Status:** done. Owner turns block today. `crates/dlabs-agent/src/api.rs:140-146` serves only `/healthz`, `/v1/models`, `/v1/invalidate` and `/v1/sessions/{id}/{messages,isolated-messages,stream}`. `send_message` (`api.rs:324-384`) awaits the whole turn.
- **Upstream:** 703772c: `widgets/AiChat/daemon/ai-chat/turns.py` (new), `main.py` (`TurnRequest`, `start_turn`, `turn_status`, `turns.prune()` in the eviction loop, `"turns"` in `/healthz` features), daemon `README.md` (turns contract), `tests/test_turns.py`. The `claude_client.py` change is the `peer_state_url()` validator that `start_turn` calls. Rust already exports this as `api::peer_state_url` (`api.rs:186-193`). I could not run git, so I read the file in the upstream working tree, not the diff. `[INFERENCE]` it carries no other behavior.
- **Rust target:** new `crates/dlabs-agent/src/turns.rs`, `pub mod turns` in `crates/dlabs-agent/src/lib.rs`, `crates/dlabs-agent/src/api.rs`.
- **Change:**
  - `turns.rs`:
    - Constants: `TURN_ID = ^[A-Za-z0-9-]{8,64}$`, `FINISHED_TTL = 3600s`, `CALLBACK_TIMEOUT = 10s`, `CALLBACK_DELAYS = [0, 2, 10]s`.
    - `struct Turn { status: Running|Done, http_status: u16, body: Value, finished_at: Instant }`.
    - `TurnRegistry { turns: Mutex<HashMap<String, Turn>>, notify: Arc<dyn Fn(String) -> BoxFuture<Result<(),String>>> }`, built with `new(notify)` and `Default` (real notify).
    - `start(id, work: impl Future<Output=(u16, Value)>, callback: Option<String>) -> Result<(), TurnExists>`: prunes first, refuses an existing id, then `tokio::spawn`s the work.
    - Run the work in an inner `tokio::spawn` and await its `JoinHandle`. A panic or error becomes `(500, {"error": "aichatd failed to process the message: {e}"})`.
    - Mark the turn done, then POST the callback. Try up to 3 times with the delays above, then give up silently.
    - `get(id)`, and `prune()` drops `Done` turns older than the TTL.
  - `callback_url(url, turn_id) -> Result<String, String>`: accept only scheme `http`, host `127.0.0.1|localhost|::1`, and path exactly `/api/ai-chat/turns/{turn_id}/done` for this same turn. Otherwise return the error "callback_url must be the loopback /api/ai-chat/turns/{turn_id}/done endpoint of this turn."
  - Real notify: reqwest `POST url`, body `{}`, headers `Content-Type: application/json`, `Accept: application/json`, `X-DLabsOS-Request: aichatd`. The header passes `crates/dlabs-http/src/origin.rs:59`. The body carries no result; the core reads the result back from the daemon.
  - `api.rs`:
    - Add `turns: Arc<TurnRegistry>` to `AppState`.
    - Refactor `send_message` into `async fn run_message(state, session_id, MessageRequest) -> (StatusCode, Value)`. Keep the existing handler as a thin wrapper.
    - New `TurnRequest`. It is a separate struct because `MessageRequest` has `deny_unknown_fields`, which cannot be combined with `flatten`. It has every `MessageRequest` field plus `turn_id: String` and `callback_url: Option<String>`.
  - `POST /v1/sessions/{id}/turns`, in this order:
    1. 422 `"turn_id must be 8-64 letters, digits or dashes."`
    2. Validate `callback_url` (422 with the message above).
    3. Validate `peer_state_url` (422).
    4. `turns.start(...)`, where the work is `run_message(...)`.
    5. A duplicate id answers 409 `"This turn_id is already in use."`.
    6. Answer **202** `{"turn_id", "status": "running"}`.
  - `GET /v1/turns/{turn_id}`:
    - Running: 200 `{turn_id, status: "running"}`.
    - Done: 200 `{turn_id, status: "done", http_status, body}`, where `body` is exactly what `/messages` would have answered.
    - Unknown id: 404 `{"error": "Unknown turn; aichatd may have restarted since it began."}`.
  - `/healthz` `features` adds `"turns"`. Call `turns.prune()` from the existing periodic loop (`manager.start_eviction_loop` or the providers sweeper).
- **Tests to port:** `test_turns.py` → new `crates/dlabs-agent/tests/turns_test.rs`. Use an injected notify that records calls, plus the `Daemon` harness from `provider_test.rs` with `MockDriver`. Cases:
  - The result is kept and the callback fires once after done.
  - A crash inside the work becomes a 500 result.
  - A turn_id is used once (409).
  - A failing callback is retried 3 times and then given up. Make the delays injectable.
  - The callback must be the loopback endpoint of this same turn.
  - Finished turns are pruned after the TTL. Make the TTL injectable.
  - Route test: POST answers 202, GET answers running and then done with the `/messages` body; an unknown id answers 404.
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-agent --test turns_test`, `cargo test -p dlabs-agent --test provider_test`

### S2.2 AiChat guest: `ai_chat_turns` table, start/poll/close, routes
- **Status:** done.
  - The owner turn holds the web request. `handle_send_message` (`widgets/AiChat/src/routes.rs:418-487`) calls `service::send_message` (`service.rs:248-285`), which calls `run_turn` (`service.rs:343-397`). `run_turn` makes a synchronous `host().http("POST", …/v1/sessions/{id}/messages)`.
  - The guest HTTP capability has a fixed 30 s timeout (`crates/dlabs-plugin-host/src/capabilities/mod.rs`, `wit_http_client::Host::send`, `Duration::from_secs(30)`).
  - The guest request is also killed at `http_timeout_s + 2` (`dlabs-plugin-host/src/manager.rs:448-450`). The default is 30 s (`package.rs:24`), and production passes `None` (`dlabs-http/src/plugin_runtime.rs:175`).
  - In Rust the problem is this 30 s cap, not PHP's single request thread. `[INFERENCE]` Any owner turn longer than about 30 s fails today with "aichatd is unreachable".
  - A `dlabs-jobs` package job does not fix it: `run-job` has a 1200 s budget (`dispatch.rs:18`), but it uses the same 30 s HTTP capability. So the worker must be the daemon registry from S2.1.
- **Upstream:** 703772c: `Models/AiChatTurn.php`, `database/migrations/2026_11_26_140000_create_ai_chat_turns_table.php`, `Services/AiChatService.php` (`startMessage`, `turnStatus`, `busyTurn`, `closeTurn`, `turnCallbackUrl`, `prepareTurn` split out of `runTurn`, `handleTurnResponse`), `Http/Controllers/AiChatController.php` (`turn`, `turnDone`, `sendMessage`), `routes.php`.
- **Rust target:** new `widgets/AiChat/server/migrations/0003_ai_chat_turns.sql`, new `widgets/AiChat/src/turns.rs` (store and close logic), `widgets/AiChat/src/service.rs`, `widgets/AiChat/src/routes.rs`, `widgets/AiChat/src/lib.rs` (mod), and `server/backend.wasm` (rebuilt).
- **Change:**
  - **Migration `0003_ai_chat_turns.sql`:**
    - Table `ai_chat_turns(id TEXT PRIMARY KEY, session_id TEXT NOT NULL, provider TEXT NOT NULL DEFAULT 'claude', status TEXT NOT NULL DEFAULT 'running', text TEXT NOT NULL, review_before TEXT, reply TEXT, usage TEXT, cost_usd REAL, error TEXT, peer_data INTEGER NOT NULL DEFAULT 0, finished_at TEXT, created_at TEXT, updated_at TEXT)`.
    - Indexes on `session_id` and on `status`.
    - Status values are `running | closing | done | failed`.
    - `review_before` holds the JSON of `PeerReview::snapshot()` (`HashMap<String, Option<String>>`). It is NULL when the chat was already tainted, and is cleared on close.
  - **`present(row)`:** keys `turn_id`, `status` (`closing` is shown as `running`), `reply` (only when done), `usage`, `cost_usd` (only when done), `message` (= error) and `peer_data`. Drop null keys.
  - **Split `run_turn`:**
    - `prepare_turn(cfg, session_id, provider) -> (session, provider, provider_fields)`: the enabled check, `first_or_create` / `move_to_provider`, and `{provider, resume_handle}` for non-Claude providers.
    - `handle_turn_response(status, body, session, provider, contact, log_text) -> Result<TurnOutcome, TurnFailure>`: today's code at `service.rs:369-396`.
    - Contact and DChat paths keep the blocking `/messages` / `/isolated-messages`.
    - Move the owner field building (`service.rs:256-268`) into `owner_turn_fields(session_id, model, effort)`.
  - **`start_message(session_id, text, model, effort, scope_context)`:**
    1. Prepare the turn.
    2. Delete `done|failed` turns whose `updated_at` is older than 7 days.
    3. Insert a running row with a uuid v4 id, `provider`, `text`, and `review_before` (NULL if `has_peer_data`).
    4. `callback_url = http://127.0.0.1:{kernel_port("core",5758)}/api/ai-chat/turns/{id}/done`.
    5. `POST {aichatd}/v1/sessions/{agent_session_id}/turns` with `{text: with_scope(..), started, turn_id, callback_url} + provider_fields + fields`.
    6. Transport error: delete the row and return `Validation("aichatd is unreachable — make sure the agent runtime is running.")`.
    7. Status other than 202: close with that reply and return `present`.
    8. 202: return `{turn_id, status: "running"}`.
    - Upstream also falls back to the blocking path when the daemon answers 404/405. Do not port that (see Notes).
  - **`turn_status(row)`:**
    - Not running: return `present`.
    - `GET {aichatd}/v1/turns/{id}`.
    - Transport error: close as failed with "aichatd stopped answering during this reply. Send the message again." if `created_at < now - (cfg.timeout + 120)s`; otherwise return `present`.
    - 404: close as failed with "aichatd restarted during this reply. Send the message again."
    - Non-2xx, or `status != "done"`: return `present`.
    - Otherwise: close with `(http_status, body)`.
  - **`close_turn` (exactly once):**
    1. Claim with `UPDATE ai_chat_turns SET status='closing', updated_at=? WHERE id=? AND status='running'`. If 0 rows change, re-read the row and return it.
    2. Otherwise run `handle_turn_response` (usage, `ai_chat_messages` history, cost).
    3. `Ok` becomes `{status: done, reply, usage, cost_usd}`. `Validation` becomes `{status: failed, error}`.
    4. Always: if `review_before` is set and the chat is now tainted, call `PeerReview::guard(&before)`. Then set `review_before = NULL`, `peer_data = has_peer_data`, `finished_at = now`.
  - **`busy_turn(session_id)`:** for each running row of the session, call `turn_status` and re-read the row. Return the first one still running.
  - **Routes** (literal paths before `/:session/*`):
    - `GET /:session/turns/:turn`: row filtered by both id and session_id. Missing: 404 `{"message": "Unknown reply."}`. Otherwise 200 `turn_status(row)`.
    - `POST /turns/:turn/done`: if the row exists, call `turn_status`. Always 200 `{"ok": true}`.
    - `POST /:session/message`:
      - Order: the `p2p-` check, validation, then busy, which answers 409 `"The previous reply in this chat is still being written."` before the rate limit. Then the rate limit, the cost cap and the scope.
      - Then `start_message`, answering `Response::status_json(202 | 422 | 200, …)` for running, failed or done respectively.
- **Tests to port:** `widgets/AiChat/Tests/Feature/AiChatTurnTest.php` → `crates/dlabs-http/tests/aichat_widget_test.rs`.
  - Harness changes: apply `0003` in `setup_aichat_app_inner`. Give `fake_aichatd` `/v1/sessions/{id}/turns` (records the body, answers 202) and `/v1/turns/{id}` (scripted running, done or 404).
  - Cases:
    - A send answers 202 at once and the turn is handed to aichatd. The posted body has `turn_id`, and `callback_url` ends in `/turns/{id}/done`.
    - A finished turn is closed once with usage and history: poll twice, expect 2 `ai_chat_messages` rows and the cost counted once.
    - A failed turn (`http_status` 422 with `cost_usd`) reports the daemon error and charges its cost.
    - A turn lost by a restarted daemon (404) fails.
    - One turn at a time per chat (409).
    - A turn is read only through its own chat (404).
    - Memory written in a turn that brought member data in is restored.
    - The memory check also runs when the turn fails.
    - An unreachable daemon refuses the send without creating a row.
    - The done callback closes the turn.
  - The existing `test_session_scope_binding_and_message_turn` keeps passing: a non-202 reply from the catch-all fake route closes the turn as done with 200.
- **Depends on:** S2.1
- **Verify:**
  - `CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path widgets/AiChat/Cargo.toml`, then copy `target/wasm-plugins/wasm32-wasip2/release/ai_chat.wasm` to `widgets/AiChat/server/backend.wasm`. `[INFERENCE]` The crate name is `ai_chat`, taken from `ai_chat::` in `Tests/`.
  - `cargo test --manifest-path widgets/AiChat/Cargo.toml`
  - `cargo test -p dlabs-http --test aichat_widget_test`

### S2.3 AiChat panel follows turns by polling
- **Status:** done. `widgets/AiChat/frontend` has no `turnPoller.js`, `followTurn`, `pendingTurn` or `aiChat.turnLost` (grep found nothing).
- **Upstream:** 703772c: `frontend/turnPoller.js` (new), `frontend/__tests__/turnPoller.test.js` (new), `frontend/chatStore.js` (`setPendingTurn`, `completeTurn`), `frontend/AiChat.svelte`, `frontend/lang/{en,id}.json`.
- **Rust target:** `widgets/AiChat/frontend/{turnPoller.js, __tests__/turnPoller.test.js, chatStore.js, AiChat.svelte, lang/en.json, lang/id.json}`.
- **Change:**
  - `turnPoller.js`: copy new.
    - `followTurn(apiBase, sessionId, turnId, {interval=1000, maxMs=20min, fetchFn})` GETs `${apiBase}/${sid}/turns/${tid}`.
    - It shares one poll per turnId and keeps going through fetch errors.
    - It resolves with the closed turn, or `{status: 'lost'}` on 404 or at the deadline.
  - `chatStore.js`: manual merge. Add `setPendingTurn` and `completeTurn`. `completeTurn` appends the answer once even when two panels waited on the turn, and returns false if it was already added.
  - `AiChat.svelte`: manual merge.
    - Import `followTurn`.
    - Reactive `waiting = sending || !!activeSession?.pendingTurn`.
    - In `send()`: on `res.status === 202 && data?.turn_id`, call `setPendingTurn`, set `handedOff = true`, then `await awaitTurn(...)`.
    - New functions `awaitTurn` and `resumePendingTurns`; call `resumePendingTurns()` in the second `onMount` (upstream line 291).
    - `finally` skips scroll and turn-end handling when the turn was handed off.
    - Rust's lines sit about one line off upstream (`onMount` at 288 vs 289, `send` at 438 vs 442). Try `apply` first.
  - i18n:
    - `aiChat.turnLost`: en "The reply did not finish. Send the message again." / id "Balasan tidak selesai. Kirim ulang pesannya."
- **Tests to port:** `turnPoller.test.js`, copied as is. Cases: polls until closed and survives a failed request; two waiters share one poll; an unknown turn is lost, and so is one past the deadline.
- **Depends on:** S2.2
- **Verify:**
  - `git -C /Users/zen/Dlabs/DApps/core-ori/core diff 684a272 57d0e9d -- widgets/AiChat/frontend > /tmp/s23.diff && git apply --check /tmp/s23.diff`
  - `node --test widgets/AiChat/frontend/__tests__/turnPoller.test.js`
  - `pnpm build`

### S2.4 Codex driver: own CODEX_HOME, login gate, `--ignore-rules`
- **Status:** done.
  - `crates/dlabs-agent/src/provider/codex.rs:84-96` has no `--ignore-rules` and sets no `CODEX_HOME`. The CLI therefore reads the user's `~/.codex`.
  - `CodexDriver` (`codex.rs:228-232`) has no `home`. `open` (`codex.rs:257-263`) checks only the binary.
  - `Providers::health` (`provider/service.rs:50-70`) reports `available` from the binary only, with no `reason`.
- **Upstream:** f5039b1 (+ merge a80abd3): `resources/python/dlabs_agents/codex.py` (`HOME_DIR = ".codex-dlabsos"`, `home`, `unavailable_reason`, `--ignore-rules`, `CODEX_HOME` in env), `driver.py` (`unavailable_reason(driver)`), `main.py` (`/healthz` `reason`; turns raise 503 `provider_unavailable` with the reason), `dlabs_agents/tests/test_agents.py` (`CodexArgvTest`, `CodexHomeTest`, `CodexEnvTest`).
- **Rust target:** `crates/dlabs-agent/src/provider/{codex.rs, mod.rs, service.rs}`, `crates/dlabs-agent/tests/provider_test.rs`.
- **Change:**
  - **Location rule:** `home = env DLABS_CODEX_HOME` (trimmed, when non-empty), else `binaries::home_dir().join(".codex-dlabsos")`. `pub const HOME_DIR: &str = ".codex-dlabsos"`. Add a `CodexDriver::with_home(path)` builder. On Windows, `binaries::home_dir()` already follows the user profile, as Python's `Path.home()` does.
  - **Login detection:** Codex is logged in only when `home/auth.json` is a file.
  - **`ProviderDriver::unavailable_reason`:** add `fn unavailable_reason(&self) -> Option<String>` to the trait. The default answers `"The {name} CLI was not found on this machine."` when `binary()` is `None`.
  - Codex overrides it:
    - No binary: `"The codex CLI was not found on this machine."`
    - No `auth.json`: `"Codex needs its own login for DLabsOS: run \`codex login\` with CODEX_HOME={home} once in a terminal."`
    - Otherwise `None`.
  - `open()` returns `TurnError(ProviderUnavailable, reason)` when there is a reason.
  - **Unavailable state shape:**
    - `Providers::health` gives each provider `"available": reason.is_none()` and `"reason": reason` (null when available).
    - `Providers::run` and `Providers::models` use the reason as the `ProviderUnavailable` message: HTTP 503 `{error: reason, code: "provider_unavailable"}`. Keep `Self::unavailable` for a provider that has no registered driver.
  - **`command()`:**
    - argv becomes `[bin, "exec", "--json", "--skip-git-repo-check", "--ignore-rules", "-C", cwd, "-s", sandbox, …]`.
    - The returned env starts with `CODEX_HOME = home`.
    - `run_turn` applies `extra_env` last (`codex.rs:150-152`), so `CODEX_HOME` wins over the process env, `driver.env` and `spec.env`.
- **Tests to port:**
  - Extend `codex_exec_options_precede_resume_and_the_prompt_comes_on_stdin` (`provider_test.rs:144`): `argv[1..9]` includes `--ignore-rules`, and env is `{CODEX_HOME: "/codex-home", DLABS_MCP_TOKEN_0: "secret"}` via `with_home("/codex-home")`.
  - New `codex_runs_only_with_its_own_logged_in_home`: a temp home gives a reason containing "codex login"; `open` returns `ProviderUnavailable`; writing `auth.json` clears the reason; with no binary the reason contains "not found".
  - New `codex_home_wins_over_the_process_and_spec_env`: a fake `codex` shell script echoes `$CODEX_HOME` as the agent message.
  - Route test: `/healthz` codex shows `available: false` and a `reason`; a Codex `/messages` answers 503 `provider_unavailable`.
- **Depends on:** -
- **Verify:** `cargo test -p dlabs-agent --test provider_test`

### S2.5 Core AiConfigService and AiChat guest: `needs_own_login`
- **Status:** done.
  - `crates/dlabs-core/src/services/ai_config_service.rs:256-282` reads `~/.codex/config.toml` and `~/.codex/models_cache.json`.
  - `provider_status` (`:109-130`) has no `reason`.
  - The AiChat settings payload (`widgets/AiChat/src/routes.rs:207-249`) has no `reason`.
  - `describe_daemon_error` (`widgets/AiChat/src/service.rs:198-215`) lacks the Codex branch.
  - `AiChat.svelte:162` has no `needs_own_login` label.
- **Upstream:** f5039b1: `app/Services/AiConfigService.php` (`CODEX_HOME`, `codexHome()`, `providerStatus()` reasons, models and default model read from codexHome), `widgets/AiChat/Http/Controllers/AiChatSettingsController.php` (`reason`), `AiChatService.php` (`prepareTurn` Codex gate, `describeDaemonError`), `frontend/AiChat.svelte:163`, `frontend/lang/*.json` (`aiChat.providerNeedsLogin`), `tests/Unit/AiConfigServiceTest.php`, `widgets/AiChat/Tests/Feature/ProviderRoutingTest.php`.
- **Rust target:** `crates/dlabs-core/src/services/ai_config_service.rs`, `crates/dlabs-core/tests/core_services_test.rs`, `widgets/AiChat/src/{service.rs, routes.rs}`, `widgets/AiChat/frontend/{AiChat.svelte, lang/en.json, lang/id.json}`, `crates/dlabs-http/tests/aichat_widget_test.rs`.
- **Change:**
  - **Core `AiConfigService`:**
    - `pub const CODEX_HOME: &str = ".codex-dlabsos"`.
    - `pub fn codex_home(&self) -> PathBuf`: `DLABS_CODEX_HOME` (trimmed), else `self.home.join(CODEX_HOME)`. Use `self.home` so `with_home` tests stay hermetic.
    - `codex_default_model` and `codex_models` read `{codex_home}/config.toml` and `{codex_home}/models_cache.json`. Change the free functions to take the codex home.
  - **`provider_status()`:**
    - `reason`: `"not_installed"` when there is no binary; `"needs_own_login"` when the provider is codex and `{codex_home}/auth.json` is not a file; otherwise null. `available = reason.is_null()`.
    - Rust-only: the codex entry also gets `"home": codex_home`, because the WASM guest cannot compute the path.
  - **Guest:**
    - Add `core_provider_status()`: `GET http://127.0.0.1:{core}/api/ai/status` with `x-dlabsos-request: 1`, the same pattern as `settings.rs:184-191`.
    - Settings payload: take `available`, `reason` and `binary` from it, as upstream does. Keep `daemon` = the healthz entry.
    - In `prepare_turn`, when the provider is `codex` and the status reason is non-null, return `Validation("Codex needs its own login for DLabsOS: run \`codex login\` with CODEX_HOME={home} once in a terminal. Until then, start a new chat on another provider.")`. This applies to both the blocking and the turn paths, so no daemon call is made.
    - `describe_daemon_error`: before the generic `provider_unavailable` branch, if `code == "provider_unavailable" && provider == "codex" && error.contains("codex login")`, return `format!("{error} Until then, start a new chat on another provider.")`.
  - **Frontend:**
    - `AiChat.svelte:162` label: `p.reason === 'needs_own_login' ? $t('aiChat.providerNeedsLogin', {label}) : …` (apply clean / manual merge).
    - i18n `aiChat.providerNeedsLogin`: en "{label} (needs its own login)" / id "{label} (perlu login sendiri)".
- **Tests to port:**
  - `AiConfigServiceTest::test_codex_is_available_only_with_its_own_login` → `core_services_test.rs`: an executable temp file as `binary_path` and a temp home give `(false, "needs_own_login")`; writing `.codex-dlabsos/auth.json` gives `(true, null)`.
  - Fix `test_ai_config_detects_models_and_normalizes_updates`: write `.codex-dlabsos/config.toml` instead of `.codex/`. The assertion `available == binary.is_string()` no longer holds for codex.
  - `ProviderRoutingTest::test_codex_without_its_own_login_never_reaches_the_daemon` → `aichat_widget_test.rs`: a session on codex with no login gives 422 whose `message` contains `CODEX_HOME=`, and the fake daemon recorded no turn.
- **Depends on:** S2.4 (the message text), S2.2 (`prepare_turn` split)
- **Verify:** `cargo test -p dlabs-core --test core_services_test`, the AiChat wasm rebuild from S2.2, `cargo test -p dlabs-http --test aichat_widget_test`, `pnpm build`

### S2.6 Reference doc: agent providers and aichatd contract
- **Status:** done. The Rust repo has no `docs/00-reference/55-agent-providers.md`, and neither `20261126-codex-app-server-spike.md` nor `20261126-agy-cli-spike.md` is in `docs/20-research/` (glob).
- **Upstream:** f5039b1 and 703772c: `docs/00-reference/55-agent-providers.md`, `docs/20-research/20261126-codex-app-server-spike.md`, `widgets/AiChat/daemon/ai-chat/README.md` (turns contract, lines 50-52).
- **Rust target:** new `docs/00-reference/55-agent-providers.md`, copy new `docs/20-research/20261126-codex-app-server-spike.md` and `20261126-agy-cli-spike.md`, `docs/README.md` index row, `CLAUDE.md` "Touching X? Read Y" row, `docs/10-planning/50-rust-desktop/45-workplan-upstream-parity.md` (record S2.x).
- **Change:**
  - Mirror the upstream doc's sections (Pieces, Capabilities table, Rules, agy specifics, Codex specifics, aichatd contract additions) with Rust pieces:
    - `crates/dlabs-core/src/services/ai_config_service.rs` (`PROVIDERS`, `codex_home`, `provider_status` reasons)
    - `widgets/AiChat/src/service.rs` and `turns.rs` (provider lock, `resume_handle`, the Codex gate)
    - `crates/dlabs-agent` (`api.rs` routes, `turns.rs`, `provider/{mod,service,agy,codex,acp,pool,policy,binaries}.rs`, `driver/claude_cli.rs`)
    - There is no `dlabs_agents` Python package.
  - Codex specifics, stated exactly:
    - `CODEX_HOME=~/.codex-dlabsos`, overridable with `DLABS_CODEX_HOME`. `~/.codex` is never used.
    - Without `auth.json` there: `/healthz` answers `available: false` with a `reason`, turns answer 503 `provider_unavailable`, core `provider_status` gives `reason: needs_own_login`, and the AiChat guest refuses the turn itself.
    - The user logs in once with `CODEX_HOME=~/.codex-dlabsos codex login`; copying `auth.json` shares the refresh token.
    - The driver passes `--ignore-rules`.
  - Contract: add `POST /v1/sessions/{id}/turns` and `GET /v1/turns/{id}` with the S2.1 shapes. The 1 h retention, 3 callback attempts and 404 after restart apply.
  - Add a "Why turns" line for Rust: the guest HTTP and request cap is 30 s, which is not PHP's single thread.
  - Leave out the DCode heartbeat line until Rust DCode reports providers (grep finds no `codex` in `plugins/DCode`).
- **Tests to port:** -
- **Depends on:** S2.1, S2.4, S2.5
- **Verify:** check the links in the new doc by reading them. No build.

## Notes
- Upstream behavior was read from the `../core-ori/core` working tree at `57d0e9d`. Run the `apply --check` commands in S2.3 before merging the frontend by hand.
- **Old-daemon fallbacks are not ported:**
  - `startMessage` falls back to the blocking path when the daemon answers 404/405.
  - `prepareTurn` checks Codex because a daemon may predate the gate.
  - aichatd (`crates/dlabs-agent`) and the AiChat widget ship in the same core build, so neither case can occur. Mark `test_a_daemon_without_the_turns_route_answers_inside_the_request` as n/a. The Codex check is still added in S2.5 so that no daemon call is made.
- `MessageRequest` has `#[serde(deny_unknown_fields)]`, so `TurnRequest` cannot `#[serde(flatten)]` it. Use a separate struct, or `From<TurnRequest> for MessageRequest`.
- `provider_test.rs` `Daemon::start` registers codex `with_binary(FAKE_AGY)`. After S2.4 it also needs `with_home(tmp)` with an `auth.json`. Otherwise `peer_state_turns_the_write_guard_on_and_codex_refuses_it` gets 503 `provider_unavailable` instead of 422 `capability_missing`, because `run()` checks availability before `require`.
- Contact and DChat replies (`answer_dchat` and `answer_contact`, run from package jobs) still block on the 30 s guest HTTP cap. This is outside this area, but it is the same root cause. Long isolated turns would need the same turns route.
- Upstream `turnStatus` treats a turn as stalled after `ai.timeout + 120` s. The guest already has `cfg.timeout` (`widgets/AiChat/src/settings.rs:47`, default 600).
- Upstream's shutdown cancellation result (`503`, code `cancelled`) is not observable in Rust: the registry dies with the process, and the core sees 404 ("restarted").
- The widget test harness applies migrations by hand (`aichat_widget_test.rs:126-133`), so add `0003` there. Never edit `0001` or `0002`.