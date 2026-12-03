# R3: DProject parity (DP0-DP8)

Upstream: `plugins/DProject` remote `origin`, ref `origin/main` (`79f6485`). Last ported: `8211a5c` (S7.x, S9.1 in [46-upstream-sync/60](../46-upstream-sync/60-dspec-dproject-dvault.md)). New: 22 commits `481afc0..ffbfa74` (`git -C plugins/DProject log --no-merges --oneline 8211a5c..origin/main`). On top, 36 Rust handlers in `src/routes.rs` answer constants (README finding), so the base port is not honest yet. Upstream tests: `Tests/Feature/*.php`; Rust tests: `plugins/DProject/Tests/*.rs`.

Package build: `CARGO_TARGET_DIR=target/wasm-dproject cargo build --release --target wasm32-wasip2 --manifest-path plugins/DProject/Cargo.toml`, copy the `.wasm` to `plugins/DProject/server/backend.wasm`, remove the target dir. Frontend: `node scripts/build-package-frontend.mjs plugins/DProject`. Tests: `cargo test --manifest-path plugins/DProject/Cargo.toml`, `node --test plugins/DProject/frontend/lib/__tests__/*.test.js`.

### DP0 Local routes do the work (no P2P needed)
- **Status:** done
- **Upstream (spec at `origin/main`):** the controller each route names in `routes.php` (`Http/Controllers/*.php`); open it per handler instead of guessing from the Rust name.
- **Rust target:** `plugins/DProject/src/routes.rs` handlers `reorder_modules`, `import_outline`, `distribute_weights`, `sync_module_pics`, `update_board_order`, `get_people_workload`, `get_person_tasks`, `search`, `get_ui_state`, `update_ui_state`, `demo_store`, `get_role_kinds`, `update_role_kinds`, `get_audit`, `run_audit`, `plant_finding`, `dismiss_finding`, `get_timeline`, `list_project_time_entries`, `create_task_time_entry`, `update_time_entry`, `delete_time_entry`, `list_module_comments`, `create_module_comment`, `list_task_comments`, `create_task_comment`, `update_comment`, `delete_comment`; `src/db_repo.rs`; append-only migrations in `server/migrations/`.
- **Change:** port each controller's validation, writes and response shape. Comments here are local only; their P2P sync is DP4.
- **Tests to port:** `BoardOrderTest`, `CommentControllerTest`, `CommentCleanupTest`, `DemoControllerTest`, `ModuleControllerTest`, `OutlineControllerTest`, `OutlineTest`, `SearchControllerTest`, `SearchTest`, `TimeEntryControllerTest`, `TimesheetTest`, `TimelineControllerTest`, `WorkloadControllerTest`, `WorkloadTest`, `TaskKindTest`, `AuditRequestsTest`, `PlantWorkTest`, `ActivityLogTest`.
- **Verify:** `pnpm parity --package DProject` lists no stub among the handlers above; DProject Rust tests pass.

### DP1 Sharing over P2P docs: invite, accept, revoke, assignment, resync, unjoined guard
- **Status:** done
- **Depends on:** R1.1.
- **Upstream:** `Http/Controllers/SharingController.php`, `Support/{DocSync,ProjectDoc,ProjectJoin,Present}.php`, `Http/Middleware/RefuseUnjoinedWrites.php`, `Models/{Membership,Project}.php`, `Listeners/DProjectMailboxListener.php`; commits `0f8b5b0` (Notifications menu for invitations: `hub/NotificationsScreen.svelte`, `store/invitations.svelte.js`, `shell/HubWindow.svelte`, `lib/hubState.js`), `cac74bc` (unaccepted invitations are not projects; `AssistantScope`, `PortfolioController`, `ProjectController`, `SearchController` scope), `2af2f84` (`store.svelte.js`: people added in the Hub appear in open projects), route `POST /projects/{project}/sharing/resync`.
- **Rust target:** `src/routes.rs` (`get_sharing`, `invite_sharing`, `respond_sharing`, `revoke_sharing`, `list_invitations`, `get_assignment`, `take_over_assignment`, `notify_assignment`, new `resync_sharing`), new `src/doc_sync.rs` (fold/push of project, module, task, person keys with upstream `ProjectDoc` field lists and topic `sha256` naming), `src/notices.rs` (`p2p.inbound` now also handles `type:"change"`), migrations for memberships.
- **Tests to port:** `ProjectSharingTest`, `SharingSchemaTest`, `TaskAssignmentsTest`, `DocSyncTest`, `DocSyncWritePathsTest`, `NoticeTest`, `RosterPublisherTest`.
- **Verify:** DProject tests; two-node check with the Docker harness ([70-docker-test-harness](../../../00-reference/70-docker-test-harness.md)) or two dev profiles: invite, accept, edit a task on one node, it appears on the other.

### DP2 Who created and last changed each task and module
- **Status:** done
- **Depends on:** DP1 (authors travel in the doc).
- **Upstream:** `95d55d1`: migration `2026_11_29_100000_add_authors_to_dproject_modules_and_tasks.php`, `Observers/AuthorStampObserver.php`, `Support/{DocSync,Present,ProjectDoc}.php` author fields; frontend `components/AuthorRows.svelte`, `inspector/{Module,Task}Inspector.svelte`, `lib/{authors,nodeDirectory}.js` (+ test).
- **Rust target:** new migration, stamping in `db_repo.rs` write paths, `doc_sync.rs`, frontend files.
- **Tests to port:** `AuthorsTest`, `authors.test.js`.
- **Verify:** parity clean for the frontend files; DProject tests.

### DP3 Change notices inbox
- **Status:** done
- **Upstream:** `a66f766`: `Http/Controllers/InboxController.php` (`GET /inbox`, `POST /inbox/read`), `Models/InboxItem.php`, migration `2026_11_29_100001_create_dproject_inbox_table.php`, `Support/{ChangeNotices,Notifier}.php`, `Listeners/DProjectMailboxListener.php`; frontend `hub/NotificationsScreen.svelte`, `lib/inboxText.js` (+ test), `shell/HubWindow.svelte`, `store/inbox.svelte.js`, `api.js`.
- **Rust target:** `src/notices.rs` (S7.5 stores mailbox notices; extend it into the upstream inbox table and kinds, do not keep two inboxes), `src/routes.rs`, new migration.
- **Tests to port:** `InboxTest`, `inboxText.test.js`.
- **Verify:** routes `GET /inbox`, `POST /inbox/read` present; parity clean for the frontend files; DProject tests.

### DP4 Comments reach every member of a shared project
- **Status:** done
- **Depends on:** DP0, DP1, DP3.
- **Upstream:** `074cf26`: migration `2026_11_29_100002_add_sync_columns_to_dproject_comments_table.php`, `Models/{Comment,InboxItem}.php`, `Support/{ChangeNotices,DocSync,Present,ProjectDoc}.php` (`comment:` keys), `components/CommentThread.svelte`, `lib/{authors,inboxText}.js`.
- **Tests to port:** `CommentSyncTest`.
- **Verify:** parity clean; DProject tests; two-node comment check.

### DP5 Accepted project catches up; syncing state; remote changes refresh
- **Status:** todo
- **Depends on:** DP1.
- **Upstream:** `f1c5774`, `6c1ca5f`: `Jobs/CatchUpSharedProject.php`, migration `2026_11_29_100003_add_synced_at_to_dproject_projects_table.php`, `SharingController` (sync state), `Support/{DocSync,ProjectJoin}.php`; frontend `components/SyncingState.svelte`, `hub/ProjectCard.svelte`, `shell/ProjectWindow.svelte`, `api.js`. `e296c3b`: `lib/remoteChanges.js` (+ test), `shell/ProjectWindow.svelte`.
- **Rust target:** a guest job (`dlabs-jobs` through the SDK job API, as `reminders.rs` does) for catch-up, `doc_sync.rs`, frontend files.
- **Tests to port:** `CatchUpSharedProjectTest`, `remoteChanges.test.js`.
- **Verify:** parity clean; DProject tests; accepting an invitation shows the syncing screen, then the filled project.

### DP6 Task dependencies mirror to and from DCode; "Push to DCode"
- **Status:** todo
- **Depends on:** DC4 (the DCode half and the core tracker contract).
- **Upstream:** `2dbdb28`: `Support/{CodeDependencies,Tracker,DocSync}.php`, `TaskController`; `d6994a3`, `ffbfa74`: push button and messages name DCode (`dialogs/pushTaskToCode.js`, catalogs).
- **Tests to port:** `CodeDependenciesTest`, the changed cases of `PlantWorkTest`, `TrackerStatusTest`.
- **Verify:** DProject and DCode tests; live: a dependency added in DProject appears in DCode's workflow board and back.

### DP7 UI: themed dropdowns, PIC row, spacing, Gantt, search and assistant placement
- **Status:** todo
- **Upstream:** `8c6cf66` (every dropdown is the themed `Combobox` with search on long lists; 20 dialog/detail/inspector files), `9f90633` (`dialogs/PicPicker.svelte`), `801e061` (spacing), `4ef74cf` (`detail/plan/PlanGantt.svelte`), `c22313e` (`Agent/AssistantScope.php`, `Mcp/Tools/{ListProjects,ListTasks}Tool.php`, `hub/HomeScreen.svelte` and the shells; `AssistantPanelTest`).
- **Depends on:** K4 (themed `Combobox` in the kernel).
- **Rust target:** frontend files; `src/mcp.rs` and the assistant scope for `c22313e`.
- **Tests to port:** `AssistantPanelTest`.
- **Verify:** parity clean for the files; screenshots of Task fields dropdown, Gantt in a short project, PIC picker.

### DP8 Frontend, catalogs, manifest and docs convergence
- **Status:** todo
- **Depends on:** DP0-DP7.
- **Change:** copy every remaining differing file under `frontend/` (68 files differ today, `dist/` excluded) and the catalogs; reconcile `manifest.json` user-visible keys; move upstream README knowledge (`481afc0`, `8972c38`, `369d9ba`, `a704497`, `1cab85e`: testing findings, sharing answers, "restart the sync listener" which in Rust means nothing to restart; say so) into `plugins/DProject/docs/`.
- **Verify:** `pnpm parity --package DProject` exits 0; DProject Rust and JS tests; `pnpm build`.
