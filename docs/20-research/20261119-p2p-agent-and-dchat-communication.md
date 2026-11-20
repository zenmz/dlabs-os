# Analysis: P2P communication (human-agent, agent-agent, DChat)

Snapshot 2026-11-19; no code changed. Maps the actual code state (checked against code, not only planning docs) for Agent-to-Agent and Human-to-Agent P2P, with DChat as the human-to-human foundation. Read before extending agent handover or workflow relay.

## 1. Summary

- **DChat (human-human) is mature:** 1:1 and group chat, group encryption with key rotation, delivery to offline recipients, files/voice/media, calls, honest receipts. Many field bugs closed and tested live across peers.
- **Human->Agent has two working paths:** AI Chat widget (owner talks to their own assistant) and DChat "reply while I'm away" (assistant answers contacts on the owner's behalf).
- **Agent<->Agent is half done.** Assistant Q&A (`ask_peer_agent`) works. Task delegation and workflow relay (Architect -> BE -> FE -> QA) are sent and received, but **the relay never advances by itself**: the function that tells the sender a step is done is called nowhere. The backlog marks the feature done.
- **Agent identity does not really exist on the mesh.** The agent profile (name, role, capabilities) is stored locally and never sent to peers; "peer agents" is the contact list with an " Agent" suffix, so role matching during relay never matches.

## 2. Current feature map

### 2.1 Human-human: DChat

Mature (see `plugins/DChat/README.md` and `plugins/DChat/docs/`). Open limit: the doc wire sends the **full snapshot** on every put; a conversation crosses the gossip frame limit around ~466 messages (`daemons/p2p/src/doc.rs` test), and growing task docs will too.

### 2.2 Human->Agent

- **AI Chat widget** (`widgets/AiChat/`): browser -> Laravel -> Python daemon `aichatd` (Claude Agent SDK) over loopback TCP. The assistant has MCP tools for desktop, task, workflow, and `ask_peer_agent`.
- **DChat "reply while I'm away" proxy** (`HandleDelegateProxyReply`, see `widgets/AiChat/README.md`): with the toggle on and the owner away, the assistant answers incoming DChat messages on the owner's behalf, marked `origin: ai_proxy`; DChat UI shows a badge.

Safeguards: isolated session without tools/MCP/memory, cost caps, rate limits (6/min session, 30/min global), known-contact senders only, randomized markers against prompt injection (details in the AI Chat README).

### 2.3 Agent<->Agent

All via the generic kernel mailbox with `app = "dagent"`; the kernel does not know the meaning.

| Message | Sender | Receiver | State |
|---|---|---|---|
| `query` / `reply` | `AskPeerAgentTool` -> `P2pAgentService::ask()` | `HandleAgentQuery` (AI Chat) answers via isolated session | **Works.** Asker waits <=25 s; answer bridged through `Cache` (`file` store, safe across processes). |
| `task_handover` | `P2pTaskHandoverService::delegateTask()` from the Task screen, MCP `task.delegate_to_peer`, or workflow | `HandleAgentTaskHandover` creates a new `todo` task + pulls blob artifacts | **Works.** Idempotent on `handover_id`. |
| `task_handover_ack` | Receiver, automatic | `HandleAgentTaskAck` marks the sender's task `acknowledged` | **Works.** |
| `task_step_completed` | `P2pTaskHandoverService::notifyStepCompleted()` | `HandleAgentStepCompleted` advances the workflow and delegates the next step | **Never sent in real use** (T1). |

Supporting: local agent profile (`/api/p2p/agent-profile`), peer agent list (`/api/p2p/peer-agents`, MCP `p2p.list_peer_agents`), `app/Services/Workflow/WorkflowStateMachine.php`, SHA-256-addressed workflow artifacts, activity audit log.

The handover receiver has no agent doing the work: the task lands as a `todo` card in the Task dashboard for a human (or the assistant, if asked via AI Chat). Today "agent-to-agent" is really an *inter-node task inbox*.

## 3. Findings (by impact)

- **T1 (high): workflow relay never advances.** `P2pTaskHandoverService::notifyStepCompleted()` is not called from `TaskController`, any MCP tool, or any listener, so the sender never receives `task_step_completed`; the workflow advances only when the owner does it manually (`workflow.advance` or the Workflow screen). `P2pWorkflowHandoverTest` passes because the inbound event is injected directly.
- **T2 (high, tied to T1): `notifyStepCompleted()` would throw if called.** Its trailing audit-log block was copied from `delegateTask()` and uses variables absent here (`$resolved`, `$recipientId`, `$self`, `$instructions`); in PHP 8 + Laravel this raises after the mailbox was sent and metadata saved, and the log content (`dispatched`, "delegated" text) is wrong. Location: end of `app/Services/P2pTaskHandoverService.php`.
- **T3 (high): `task_step_completed` is not idempotent and the sender is unchecked.** `HandleAgentStepCompleted` does not check whether the step was already completed (the kernel mailbox is at-least-once; see the mailbox section of [`30-p2p-mesh-fabric.md`](../10-planning/30-p2p-mesh-fabric.md)), so a relay redelivery calls `advanceStep()` twice and **skips a step**; it does not check `isKnownContact($sender)` (the handover listener does); it does not check the sender is the assigned peer (`assignee_peer_id`), so anyone knowing `workflow_uuid` can advance the workflow.
- **T4 (medium): no agent identity on the mesh.** The mesh-fabric plan says `kind: human|agent` and `role` per contact exist in `ContactStore`; in code the `Contact` struct (`daemons/p2p/src/contacts.rs`) has only `endpoint_id`, `nickname`, `enc_pubkey`, `enc_pubkey_sig`, `updated_at`. The agent profile (`p2p_agent_profile` in settings) is never sent to peers. `P2pAgentService::listPeerAgents()` fabricates an "X Agent" entry for **every** contact with `role` always `peer_agent`, so `HandleAgentStepCompleted::findMatchingPeerAgent()` never finds a matching role and picks the **first trusted online peer**: a QA step can go to anyone.
- **T5 (medium): three P2P listeners registered twice.** `php artisan event:list` shows `CaptureAgentReply`, `LicenseFeedIngestListener`, `MailboxMessageFoldListener` each registered twice (manually in `AppServiceProvider` and by Laravel auto-discovery of `app/Listeners/`), so each inbound event is processed twice. For DChat fold probably only duplicate work (same-key put is a no-op), but check blob pulls and license feed ingest.
- **T6 (medium): away proxy can answer old messages.** The daemon emits a `change` event for every new key during catch-up sync (`merge_and_emit` in `doc.rs`); the proxy ignores message age (`ts` in the key). Scenario: owner's node comes online after a night, status away, toggle on: the assistant answers yesterday's messages one by one (limited to 6/min per conversation). The proxy also answers in **groups**, not only 1:1, and it is unclear whether the daemon holds the group key when the DChat tab is closed; if not, the AI receives ciphertext. Both need testing.
- **T7 (minor):** stale comments in `AskPeerAgentTool` (`/agent/*`, `agentproto/`) and `TODO(dchat-delegate)` in `HandleDelegateProxyReply`; a late `task_handover_ack` overwrites `completed` with `acknowledged`; `ask_peer_agent` blocks the MCP process up to 25 s; stray `.venv` under `widgets/AiChat/daemon/ai-chat/Projects/core/storage/...` (spaced-path leftover; check if tracked).

---

## 4. Proposed development (priority order)

**Phase A: make the agent relay actually work.**
1. Call `notifyStepCompleted()` when a handover task is marked done (Task screen, MCP `task.update`) and fix its log block (T1, T2).
2. Make `HandleAgentStepCompleted` idempotent and check the sender: known contact + equals the active step's `assignee_peer_id` + matching `step_id` (T3).
3. With no peer of the matching role, do not pick a random peer: create a local task and ask the owner to choose (T4, interim before agent identity).
4. Remove the duplicate listener registration (T5).
5. Live two-node test: delegate -> ack -> complete -> next step automatically.

**Phase B: agent identity and capabilities on the mesh.**
- Broadcast the agent profile (name, role, capabilities, ready/busy) to peers via a per-node `feed()` or a `dagent/profile` mailbox query, with no domain code added to the Rust kernel.
- `listPeerAgents()` reads the broadcast profiles instead of inventing them from contacts.
- Update `30-p2p-mesh-fabric.md` section 3 to match the code.

**Phase C: receiving agent that can work on its own (with permission).**
- Opt-in per node: handovers from trusted contacts may be worked by the local assistant automatically, with cost cap and allowed-tool list (same safeguards as the DChat proxy).
- Default stays "lands as todo, human decides", consistent with per-send decisions in DChat package sending.
- Add a decline/defer path (`task_handover_declined`); the receiver can currently only accept.

**Phase D: Human<->Agent in DChat.** Assistant as a visible participant (`@assistant` in groups); owner-visible assistant Q&A history; away proxy ignores messages older than away start, optional 1:1-only, return summary (T6); draft-approval mode.

**Phase E: foundations for scale.**
- Doc wire deltas instead of full snapshots (the ~466-message limit also applies to task/workflow docs).
- Per-document/per-role write permission (largest open question in `30-p2p-mesh-fabric.md` section 4) before opening the mesh to not fully trusted parties.

## 5. Decisions needed

1. Is "agent-to-agent" enough as an **inter-node task inbox** (humans still do the work), or should receiving agents work automatically (Phase C)?
2. Do Phase A fixes come before new features? Proposed: yes, since the backlog already marks this feature done.
3. Agent identity (Phase B): broadcast via `feed()` or query directly via mailbox?

