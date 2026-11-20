# Backlog

Platform capabilities delivered from the long-term backlog; no open items remain here. Open work lives in `.dlabs/handovers/pending-work.yml` and each package's `docs/pending-work.yml`.

- [x] **MCP Manager:** unified MCP management in core exposing local tools/resources to desktop AI agents (Claude Code, Antigravity, Cursor); one-click config generator and `desktop.list_installed_packages` tool.
- [x] **Task Dashboard & Calendar:** personal task tracker and calendar inside the desktop workspace (`@dlabsos/ui` conventions): List, Kanban, Calendar views and AI MCP tools.
- [x] **P2P as a generic mesh fabric:** multi-agent/team collaboration substrate (human vs agent identity, provenance audit trail, task handover via generic mailbox). See [`30-p2p-mesh-fabric.md`](30-p2p-mesh-fabric.md).
- [x] **CA & multi-community UX:** trusted-CA pubkey management and isolated room/community membership UI (`P2pCaDialog.svelte`, `caStore.js`, MCP `p2p.ca_status`).
- [x] **`RelayOutboxStore` compaction:** store-and-forward archive optimization (`P2pService::mailboxDiagnostics`, `mailboxCompact`, `p2p:mailbox-compact`, MCP `p2p.mailbox_diagnostics`, Queue & Mailbox tab in `P2pCaDialog.svelte`).
- [x] **Multi-agent workflow state machine:** chained agent workflow (Architect -> Backend -> Frontend -> QA) over the opaque P2P mailbox; deterministic `WorkflowStateMachine`; MCP `workflow.create|status|advance|list`; UI `WorkflowStepper.svelte`, `WorkflowDialog.svelte`, `workflowStore.js`.
- [x] **Real-time P2P CRDT task board (`doc(topic)`):** Automerge LWW document (`taskCrdtBridge.js`) bound to the Kanban board in `taskStore.js`; reconcile endpoint `/api/tasks/sync-remote`; anti-echo detection; live-sync indicator in `TaskDialog.svelte`.
- [x] **P2P artifact & blob transfer:** SHA-256-addressed encrypted artifacts (specs, OpenAPI, git diffs, QA reports) via the blob daemon ALPN (`blobSend`/`blobPull`); REST `/api/workspace/workflows/{uuid}/artifacts`; MCP `workflow.attach_artifact|get_artifact|list_artifacts`; [`ArtifactPreviewModal.svelte`](../../resources/js/kernel/desktop/ArtifactPreviewModal.svelte).
- [x] **Activity timeline & audit trail:** central audit log (`workspace_activities`, `WorkspaceActivityLogger`), REST `/api/workspace/activities`, MCP `workspace.audit_log`, [`ActivityTimelineModal.svelte`](../../resources/js/kernel/desktop/ActivityTimelineModal.svelte) using `@dlabsos/ui` `Timeline.svelte`.
- [x] **Bundle verification & smoke-test matrix:** `core:bundle-inspect`; binary magic-byte checks (PE `4d5a`, ELF, Mach-O); installer script syntax validation (`install.ps1`, `install.sh`, `%~dp0`); build-leftover filtering (`target/`, `.venv/`, `tests/`).
- [x] **System health, daemon monitoring & auto-healer:** live `drunnerd` monitor, REST `/api/workspace/system/*`, `runner:status`, MCP `system.health_check` and `system.restart_daemon`, `DaemonHealthDialog.svelte`.
