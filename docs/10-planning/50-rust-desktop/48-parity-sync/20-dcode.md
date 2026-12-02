# R2: DCode parity (DC0-DC9)

Upstream: `plugins/DCode` remote `upstream`, ref `upstream/main` (`ed32e6d`). Last ported: `d953679` (S5.13 in [46-upstream-sync/50-dcode](../46-upstream-sync/50-dcode.md)). New upstream commits: `b2a882e`, `a65ffec`, `ad2d9cc`, `fdd57fd`, `ee291e4`, `2b2c0a9`, `f2cc54b`, `223e0c4`, `170095f`, `5eb840e`, `ce299a3`. Frontend drift: 43 files under `frontend/` differ from `upstream/main` (`git -C plugins/DCode diff --stat HEAD upstream/main -- frontend ':!frontend/dist'`). Upstream feature tests live in `Tests/Feature/*.php`; Rust tests in `plugins/DCode/Tests/*.rs`.

Package build for every task that touches `src/`: `CARGO_TARGET_DIR=target/wasm-dcode cargo build --release --target wasm32-wasip2 --manifest-path plugins/DCode/Cargo.toml`, copy `target/wasm-dcode/wasm32-wasip2/release/*.wasm` to `plugins/DCode/server/backend.wasm`, remove `target/wasm-dcode`. Frontend: `node scripts/build-package-frontend.mjs plugins/DCode`. Tests: `cargo test --manifest-path plugins/DCode/Cargo.toml`, `node --test plugins/DCode/frontend/lib/__tests__/*.test.js`.

### DC1 Centered project switcher, centered Quick Open and Command Palette
- **Status:** done
- **Done:** copied `QuickOpenDialog.svelte` and `CommandPaletteDialog.svelte` whole from `upstream/main`; ported the centered `.dc-project-switch` toolbar popover (`switchProject`, `removeProject`, `projectMenuOpen`) and `.dc-spotlight-backdrop` container in `App.svelte`; updated `app.empty.description` and dropped the removed `app.picker.*` keys (keeping `app.picker.addFolder`) in `frontend/lang/{en,id}.json`. Verified visually in the dev app (`127.0.0.1:15758`) with two open projects and centered spotlight dialogs (`dx=0.0px, dy=0.0px`).
- **Upstream:** `2107a76` (`frontend/App.svelte`: `.dc-project-switch` popover centered in the window top zone, `switchProject`, "Open project" goes straight to the folder dialog; removes `.dc-add-picker`, `pickerQuery`, `pickedGroup`, `groupName`), `a65ffec` (`App.svelte` spotlight anchoring, `components/{QuickOpenDialog,CommandPaletteDialog}.svelte`), `223e0c4` and `ee291e4` touch the same block.
- **Rust target:** `plugins/DCode/frontend/App.svelte`, `components/QuickOpenDialog.svelte`, `components/CommandPaletteDialog.svelte`, `frontend/lang/{en,id}.json`.
- **Change:** port only the project-switcher and spotlight hunks of `App.svelte` now (the rest of the file converges in DC9): markup, `switchProject(projectId)`, `projectMenuOpen`, styles `.dc-project-switch`, `.dc-project-trigger`, the spotlight container. Copy the two dialog files whole. Keep the Rust backend calls the switcher needs (`/open-projects` GET/POST/DELETE already real; `PUT /open-projects` is DC0). Drop the old `app.picker.*` keys only if upstream dropped them.
- **Visual:** with two projects open, the switcher sits centered above the editor area, its popover lists open projects with the active one checked and an "Open project" entry; Cmd/Ctrl+P and Cmd/Ctrl+Shift+P open centered inside the DCode window, not the screen.
- **Verify:** `pnpm parity --package DCode --files frontend/components/QuickOpenDialog.svelte,frontend/components/CommandPaletteDialog.svelte` clean; `node scripts/build-package-frontend.mjs plugins/DCode`; screenshot of the switcher closed and open.

### DC0 No constant answers: git, personas, schedule, open projects, terminal, mission control, dependencies
- **Status:** done
- **Upstream:** `Http/Controllers/GitController.php` (`unstage`, `discard`, `tag`, `branch`, `cherryPick`, `revert`, `merge`, `reset`, `remotes`, `fetch`, `pull`, `push`), `PersonaController::{update,destroy}`, `ScheduleController::{show,update}`, `OpenProjectController::update`, `TerminalController::close`, `MissionControlController::running`, `TaskController::syncDependencies` (+ `Support/DependencyGuard.php`).
- **Rust target:** `plugins/DCode/src/routes_git.rs` + `src/git.rs` (same `process::Command` runner as `status`), `routes_tasks.rs`, `routes_state.rs`, `db_repo.rs`; append-only migrations under `server/migrations/` if a table is missing.
- **Change:** implement each handler with upstream validation messages, status codes and shapes. `terminal/close` closes the session on the core PTY service the terminal was opened on (S5.3), or answers upstream's `503` text when no PTY service runs. `mission-control/running` lists the real running task runs (`crates/dlabs-agent/src/tasks.rs`). `tasks/{task}/dependencies` replaces the edge set with the cycle guard of `DependencyGuard`.
- **Tests to port:** `GitControllerTest` (each operation against a temp repo), `PersonaControllerTest`, `ScheduleControllerTest`, `WorkbenchStateControllerTest`, `MissionControlControllerTest`, the dependency cases of `TaskControllerTest`.
- **Verify:** `pnpm parity --package DCode` reports 0 stubs; `cargo test --manifest-path plugins/DCode/Cargo.toml`.

### DC2 Git panel with repos nested inside the project
- **Status:** done
- **Upstream:** `223e0c4`: `GitController::repos` + route `GET /git/repos`, `frontend/lib/gitRepos.js` (+ test), `components/SourceControl.svelte`, `components/GitGraph.svelte`, `layouts/GitLayout.svelte`, `App.svelte` repo selection, `api.js` `gitRepos`.
- **Rust target:** `src/routes_git.rs`, `src/git.rs` (reuse the nested-repo discovery S5.9 built for quick open), frontend files above.
- **Change:** `GET /git/repos?cwd=` lists the project root repo and nested repos with upstream's shape and order; the Git page picks a repo and every git call uses its path. Copy the frontend files whole.
- **Tests to port:** the `repos` cases of `GitControllerTest`; `gitRepos.test.js`.
- **Verify:** parity clean for the listed frontend files and route `GET /git/repos` present; Git page screenshot in `/Users/zen/Dlabs/DApps/core` (core repo with nested `plugins/*` repos) showing the repo picker.

### DC3 Inline ghost-text completion and Cmd/Ctrl+K inline edit
- **Status:** done
- **Upstream:** `b2a882e`: `Support/Ai/AiCompletion.php`, `AiController::{complete,inlineEdit}`, routes `POST /ai/complete`, `POST /ai/inline-edit`, `Support/Ai/AiSettings.php` (inline keys), `AiEngines.php`; frontend `lib/inlineCompletion.js`, `lib/inlineCompletionLogic.js` (+ test), `components/FileViewer.svelte`, `components/AiSettingsDialog.svelte`, `layouts/ExplorerLayout.svelte`, `App.svelte`, `api.js`.
- **Rust target:** `src/routes_ai.rs`, `src/agent.rs` (engine call through the same agent runtime path as AI chat, `crates/dlabs-agent`), settings in the guest settings table.
- **Change:** port the prompt building, truncation, debounce contract and response shape of `AiCompletion`. When the selected engine cannot answer, return upstream's `EngineUnavailable` shape, never an empty suggestion that looks like success.
- **Tests to port:** the `complete` and `inlineEdit` cases of `AiControllerTest` with a fake engine (`FakesAiEngines.php` → a Rust fake); `inlineCompletionLogic.test.js`.
- **Verify:** parity clean for the listed files; `cargo test --manifest-path plugins/DCode/Cargo.toml ai`; live: typing in a file shows ghost text with Antigravity selected, Cmd/Ctrl+K opens the inline edit box.

### DC4 Tasks on DCode AI engines, workflow board, Coding/Task mode, dependency mirror
- **Status:** done
- **Upstream:** `ad2d9cc`: `Support/Ai/AiRun.php`, `Support/TaskRunPrompt.php`, `Support/Ai/EngineUnavailable.php`, `Support/TrackerDependencies.php`, `Support/Workbench.php`, `Http/Controllers/{AgentController,AiController,TaskController}.php`, `Http/Middleware/VerifyAgentToken.php`, `Models/DCodeTask.php`, `Observers/TrackerMirrorObserver.php`, `Support/AgentHeartbeat.php`, `Support/Ai/AiTaskContext.php`; frontend `components/{TaskWorkflow,TaskPage,TaskRow}.svelte`, `layouts/TasksLayout.svelte`, `lib/{taskView,taskProposals}.js` (+ tests). `170095f`: `TaskWorkflow.svelte`, `lib/taskView.js` dependency-flow ordering and straight spaced arrows. Core contract `6f406eac` (`../core-ori/core`: tracker and workbench mirror dependency edges as diffs).
- **Rust target:** `crates/dlabs-agent/src/tasks.rs` (task runs on the DCode AI engine the settings pick), `plugins/DCode/src/{routes_tasks,ai_task_context,workbench,agent}.rs`, the tracker/workbench contract in `crates/dlabs-agent-mesh` or `crates/dlabs-plugin-sdk/src/extensions` (wherever the Rust tracker bridge lives), DProject side in DP6.
- **Change:** a task run builds its prompt with `TaskRunPrompt` and runs on the configured engine, failing with `EngineUnavailable` when that engine cannot run; Coding/Task mode switch in the Tasks layout; the workflow board orders by dependency flow; dependency edges mirror to the tracker as diffs (add/remove), not full sets.
- **Tests to port:** `TaskRunPromptTest`, `TrackerDependenciesTest`, `TaskAiReliabilityTest`, the changed cases of `AgentControllerTest`, `AiControllerTest`, `AiTaskContextTest`; `taskView.test.js`, `taskProposals.test.js`.
- **Depends on:** DC0 (`tasks/{task}/dependencies`).
- **Verify:** parity clean for the listed files; `cargo test -p dlabs-agent`, DCode tests; live: create two dependent tasks, the board draws one arrow and runs the first on Antigravity.

### DC5 AI settings in titled sections; reload keeps the last opened project
- **Status:** done
- **Upstream:** `fdd57fd`, `ee291e4`: `components/AiSettingsDialog.svelte`, `OpenProjectController` (last opened project survives reload), `Tests/Feature/WorkbenchStateControllerTest.php`.
- **Rust target:** `frontend/components/AiSettingsDialog.svelte`, `src/routes_state.rs`.
- **Verify:** parity clean for `AiSettingsDialog.svelte`; reload the workspace with project B active, DCode reopens on B.

### DC6 Claude models listed with versions (all OSes)
- **Status:** done
- **Upstream:** `f2cc54b`: `Support/Ai/AiModels.php`, `Tests/Feature/AiModelsTest.php`.
- **Rust target:** model listing in `crates/dlabs-agent` (the place S5.5 reads models from) and `plugins/DCode/src/routes_ai.rs`.
- **Change:** port the model discovery and version labels, including the Windows paths (`%USERPROFILE%`, `.cmd` shims) under `#[cfg(windows)]`.
- **Tests to port:** `AiModelsTest`.
- **Verify:** `cargo test -p dlabs-agent models`; `GET /api/plugins/dcode/ai/models` lists Claude models with versions.

### DC7 Mission Control caption wraps, oversized scene scrolls
- **Status:** todo
- **Upstream:** `2b2c0a9`: `layouts/MissionControlLayout.svelte`.
- **Change:** copy the file.
- **Verify:** parity clean for the file.

### DC8 Windows executables (termd, audit runner)
- **Status:** todo
- **Upstream:** `5eb840e`, `ce299a3`: `manifest.json` daemon entries with `.exe`, `daemon/dcode-audit/audit_main.py`.
- **Change:** none in code: termd is replaced by the core PTY service (S5.3) and the audit runner is gone under D13. Record both as allowlisted manifest differences with that reason. Confirm the core PTY path starts on Windows by reading `crates/dlabs-pty` `#[cfg(windows)]` code; if it does not, write it under **Remaining**.
- **Verify:** `pnpm parity --package DCode` lists the manifest keys as allowed.

### DC9 Full frontend, catalogs and manifest convergence
- **Status:** todo
- **Depends on:** DC0-DC8.
- **Upstream:** `upstream/main` tree.
- **Rust target:** every remaining differing file: `App.svelte`, `api.js`, `components/{AiPanel,DiffView,FileViewer,SourceControl,TaskPage,TaskRow}.svelte`, `layouts/{ExplorerLayout,GitLayout,TasksLayout}.svelte`, `lib/vscodeTheme.js`, `frontend/lang/{en,id}.json`, `manifest.json`; local-only `lib/agentStream.js`.
- **Change:** copy each file from upstream, then check what it calls against the Rust routes. Where the frontend needs something the guest lacks, add it to the guest. `lib/agentStream.js` (Rust-only blocking `/messages` path for Antigravity, S5.13) stays only if upstream's `AiPanel.svelte` cannot reach the Rust AI chat otherwise; then allowlist it with that reason and keep `AiPanel.svelte` byte-equal by moving the call behind `api.js`. `lang/{en,id}.json` at the package root are backend catalogs: they must hold every key the guest returns (upstream `lang/*/*.php` `ai`, `dependencies`, `mesh`, `projects`, `tasks` gained keys).
- **Visual:** Explorer, Git, Tasks (list and workflow), Mission Control, AI panel and settings, each screenshot.
- **Verify:** `pnpm parity --package DCode` exits 0 (only allowlisted differences); `node --test plugins/DCode/frontend/lib/__tests__/*.test.js`; DCode Rust tests; `pnpm build`.
