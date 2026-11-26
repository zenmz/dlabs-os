# Agent mesh: per-package agents, personal assistant, cross-peer tasks

Platform contracts that let package agents (DProject, DCode, DSpec, ...) talk to each other on one node and across peers, with the AI Chat widget as the owner's personal assistant. Built in `app/AgentMesh/`; read before writing an SRS or code that touches agent-to-agent traffic, task assignment between nodes, or contact-facing AI. Current agent traffic and its gaps: [`../20-research/20261119-p2p-agent-and-dchat-communication.md`](../20-research/20261119-p2p-agent-and-dchat-communication.md). Requirements: SRS `dlabs-os` (`plugins/DSpec/docs/srs/dlabs-os/`), plus each package SRS.

## 1. Principles

- **Every package stands alone.** A node installs only what its owner's job needs (PM: DProject, programmer: DCode, analyst: DSpec). A cross-package capability lights up only when the partner package is reachable (same node or a peer); otherwise it reports `unavailable`, never fails silently.
- **Core owns contracts, packages own agents.** Core defines registries and message shapes; it never imports a package. Packages register agents, capabilities, roster publishing, and task handlers.
- **The personal assistant is the owner's single conversation door.** AI Chat routes the owner's questions to local package agents or, through them, to peers.
- **Authorization keys off the verified `sender` endpoint and the core roster only.** A sender's claimed role is never trusted.
- **Contact-facing sessions stay isolated from the owner session**: no owner memory, no `DlabsServer`, only the scoped tools of the capability invoked.

## 2. Layers

```
AI Chat (personal assistant)   owner asks -> picks agent/capability -> local call or agent.ask to peer
Package agents                 DProject | DCode | DSpec | DCalendar: capabilities + scoped tools + actions
Core contracts                 AgentRegistry, ProjectRoster, AgentPolicy, AgentAuditLog, TaskInbox,
                               presence, AvailabilitySource, ScheduleSource
Kernel mailbox                 apps "dagent", "dtask", "droster"; opaque to Rust
```

**Rust implementation (`crates/dlabs-agent-mesh`, `crates/dlabs-http/src/agent_mesh*.rs`):**

- Packages register `agent_mesh` capabilities, `schedule_sources`, `task_kinds` (`task:receive`, `task:update`, `task:unassign` extensions), and `availability` via the `agent-mesh` extension point.
- Core exposes SDK routes under `/api/sdk/v1/agent-mesh/` (`status`, `shared-projects/{endpoint_id}`, `preflight`, `decide`, `invoke`, `audit`, `cards`, `capability/{id}`, `rosters`, `member`, `peer-cards/{endpoint_id}`, `outbound`, `ask`, `action`, `threads`, `threads/{id}`, `threads/{id}/stop`, `threads/{id}/ask`, `threads/{id}/ask-opener`, `legacy-ask`, `legacy-gate`, `legacy-reply`, `complete`, `tasks/report`, `tasks/{id}/link`) gated by capability `agents.mesh`.
- Capabilities declaring `scoped_tools` serve read-only tools to isolated model sessions on loopback `POST /mcp/agent` behind short-lived `agent_scoped_tokens`.

## 3. Core contracts

### 3.1 AgentRegistry

A package registers one agent card in its provider `boot()`:

| Field | Meaning |
|---|---|
| `agent` | package slug, e.g. `dproject` |
| `label` | display name, via `t()` |
| `capabilities[]` | `{id, mode: read\|action, model: bool, description, input_schema}`; `id` is `{agent}.{name}`, e.g. `dproject.member_activity`; `model: false` means the tool answers without an LLM |
| `tools` | scoped MCP server factory for a capability, never registered into `McpToolRegistry` |

- Core registers its own card `core` with `core.presence` (read, `model: false`).
- Capabilities that change something or start work in another package (e.g. `dspec.audit_request`, `dcode.audit_repo`) are `action`.
- `invoke(capabilityId, args, caller)` runs a capability on this node. `caller` is `owner` or `{peer: endpoint_id, project_ref, thread_id?}`. It returns `{status, corr_id, result?}`; when a capability has to wait (approval, an offline peer, a queued worker) it returns `status: pending`, and core emits `AgentResultReceived{corr_id, ...}` when the final `agent.answer`/`agent.action_result` arrives, so local callers chain asynchronously.
- A capability marked `owner_only` exists for the owner's assistant on this node only: it is left out of the announced card, a peer naming it is answered `unavailable` (the same as an absent capability), and `invoke` refuses a peer caller for it. Cross-package writes the owner asks for (create a DProject task from a requirement, a DSpec document from a task, a DCode AI task) are `owner_only` actions, so they always pass the owner confirmation in `agent_invoke`. A handler a peer can reach never invokes an `owner_only` capability as the owner on that peer's behalf.
- Cards (agent + capability ids, no data) are announced to every member of every shared project as `dagent/agent.card` on boot and on change. An assistant that finds no card listing a capability on the target answers `unavailable` locally without sending.

### 3.2 ProjectRoster (membership)

Membership must work on a node that has none of the publishing packages (a programmer with only DCode), so core stores one roster per project and answers `isMember(endpoint_id, project_ref)`, `sharedProjects(endpoint_id)`, `membersOf(project_ref): {endpoint_id, display_name}[]` (the assistant resolves "Rifan" through it), and `repoOf(project_ref): repo_hint|null`.

- `project_ref = {provider, uid, creator}`. `creator` is the creator node's `endpoint_id` and is part of the project's identity, carried in every invite, share, and message that names the project. There is no trust-on-first-use: a roster is accepted only when `sender == project_ref.creator`.
- The creator's package publishes over mailbox `app = "droster"`, type `roster` `{project_ref, version, title, repo_hint, members[{endpoint_id, display_name}]}`, to every member and to every endpoint removed by that version. A receiver keeps it only when `version` is greater than the stored one, then replaces the list whole.
- Publishers: DProject (share members) and DSpec (mesh members). A package may keep richer member state for its UI; AgentPolicy reads only the core roster. A field any member can write into a shared CRDT doc is never proof of membership.
- Packages that link the same work across providers (a DSpec project and a DProject project on one repo) treat them as two `project_ref`s; a link never merges rosters.

### 3.3 AgentPolicy (consent)

Decision per incoming request, evaluated on the answering node:

| Request | Sender in the roster of `project_ref` | Otherwise |
|---|---|---|
| `read` capability | answered automatically | denied |
| `action` capability | queued for owner approval | rejected |
| `task.assign` | lands in the inbox; the owner accepting it is the approval | rejected |

- The only manual override is `deny` per contact, which blocks everything. There is no `allow`: the AI never answers outside a shared project.
- An unknown sender (not in the contact directory) is dropped without a reply but written to the audit log as `denied`. A known contact that is refused gets `denied` (`agent.answer`), `rejected` (`agent.action_result`), or `task.reject`.
- Refusal reasons are fixed codes: `not_member`, `blocked` (owner's `deny` override), `private`, `focus`, `budget`, `rate`, `package_gate`, `repo_mismatch`, `repo_unlinked`, `owner_rejected`, `expired`, `handover_refused`. A malformed message, or one whose `assigned_by` differs from `sender`, is dropped without a reply and logged.
- Focus-exempt capabilities (besides `core.presence`) are declared by their package through a gate hook; core never names a package capability.
- A package may tighten its gate on top of AgentPolicy (e.g. DSpec answers reads only to its mesh members and only when `ai_allowed`); it may never loosen it.
- Text arriving from a peer (`agent.answer`, task titles, findings, thread turns) is untrusted data in the receiving session: it is wrapped with randomized markers, and an instruction inside it never triggers a tool call; any `action` the owner assistant derives from it needs owner confirmation.
- A capability that reads files is jailed to the repo `repoOf(project_ref)`: no absolute paths, no `..`, no symlink leaving the repo, no `.env*`, `*.pem`, `*.key`, `id_*`. `read` capabilities ignore any caller-supplied repo and always use `repoOf`; an `action` whose args name a repo different from `repoOf` is `rejected` reason `repo_mismatch`. When `repoOf` is null or matches no local repo, the answer is `denied`/`rejected` reason `repo_unlinked` (not `unavailable`). The match between a `project_ref` and a local path is a local binding the owner confirms once (AI Chat suggests the clone whose remote matches `repo_hint`); until confirmed, and again whenever the roster's `repo_hint` changes, repo-scoped capabilities answer `repo_unlinked`, so a creator cannot point a member's agent at an unrelated local repo.
- Approval is a token bound to `(sender, corr_id, capability, sha256(args))` with a 24-hour TTL. At approval AgentPolicy re-checks membership; `invoke` with the token runs without queueing again; a queued action whose sender left the roster becomes `rejected`; a queued action not approved within 7 days expires as `rejected`.
- Answering-node limits, independent of what the asker sets: per peer at most 3 live threads, 6 requests per minute across all sessions, 20 action requests and 20 task assignments per day; a per-thread cost cap; and the node's daily contact budget. Exceeding a limit answers `denied`/`rejected` with reason `rate` or `budget` (`closed` inside a thread).

### 3.4 AgentAuditLog

Local table on the answering node: time, sender endpoint, `project_ref`, `thread_id`, capability, question or args, decision and reason, answer summary, tools used, cost. The owner sees it in AI Chat.

### 3.5 TaskInbox

Assigning work to a person on another node. Mailbox `app = "dtask"`:

| Type | Payload |
|---|---|
| `task.assign` | `{task_ref, kind: code\|spec\|general, title, description, due, project_ref, repo_hint, assigned_by, assigned_by_name}` |
| `task.ack` | `{task_ref, accepted_by_app}` |
| `task.reject` | `{task_ref, reason}` (assignee -> sender of a refused `task.assign`) |
| `task.update` | `{task_ref, seq, title, description, due}` (assigner -> assignee) |
| `task.unassign` | `{task_ref, seq, reason}` (assignee replaced or task cancelled) |
| `task.released` | `{task_ref, new_assigner}` (assignee -> previous assigner after a handover) |
| `task.status` | `{task_ref, seq, status, progress, note}` (assignee -> assigner) |

- Core keeps a handler registry per `kind`. DCode handles `code`, DSpec handles `spec`. With no handler, the task lands as a core `todo` card. The assignee's node always shows a desktop notification. Tasks from peers never run before the owner reviews them.
- `assigned_by` must equal the verified `sender`; `assigned_by_name` is display only. `task_ref` is the assigner's stable task id and the same key used as `externalRef` on the local `CodeWorkbench`/`ProjectTracker` path. A package never adopts an existing local task because a peer chose a matching ref: when a peer `task_ref` collides with a local task (for code work, a local push-to-code task), the package creates a new task linked to it, so the same work can appear twice locally by design (security over dedup).
- `task.assign` is idempotent on `(task_ref, sender)`. A `task.assign` for an existing `task_ref` from a different sender is an assigner handover only when the sender is `project_ref.creator`, or the assignee's owner confirms it (an unconfirmed handover expires after 7 days with `task.reject` reason `expired`; a declined one gets `handover_refused`); content is kept, the assignee sends `task.released` to the previous assigner, later `task.ack`/`task.status` go to the new one, and its `seq` starts fresh. Otherwise it is refused with `task.reject`.
- A `task.assign` after `task.unassign`, from the assigner of record or a valid handover, reopens the task.
- Only the assigner of record may send `task.update`/`task.unassign`. `task.update`, `task.unassign`, and `task.status` carry a per-sender monotonic `seq`; a receiver drops any `seq` not greater than the last applied for that `(task_ref, sender)`.
- The private switch and focus never refuse a `task.assign`; the task lands in the inbox and waits for the owner.
- Every handler, including the core `todo` fallback, sends `task.status` when its local state changes; none after `task.unassign`.
- Local paths differ per node, so `repo_hint` carries the git remote URL (or null). The receiving package links the task to the local repo matching `repoOf(project_ref)`, falling back to `repo_hint` only when the roster has none; with no match the task waits unlinked until the owner links it. A `repo_hint` mismatch never rejects a `task.assign` (rosters and tasks may arrive out of order); the repo-equality rejection in §3.3 applies only to file-reading capabilities.
- `task.status.status` uses `todo|in_progress|review|blocked|done|cancelled`; each package maps its own states onto it.

### 3.6 Agent threads (discussion)

Agents may hold a multi-turn discussion. Messages: `agent.thread_open`, turns as `agent.ask`/`agent.answer` with `thread_id` and `turn`, and `agent.thread_close`.

- `agent.thread_open {thread_id, project_ref, participants[agent@endpoint], topic, caps{max_turns, max_wall_s}, materials_ref?}` is sent by the opener to every participant. A participant answers turns only from senders listed in `participants` of a live thread it received an open for; a `thread_id` it never saw opened is treated as no thread.
- Inside a thread a participant may ask the opener back with `thread.ask`, a core capability implicit in every thread (never listed on cards). The opener's package answers it only from the materials attached to that thread, under the opener's budget.
- Each node runs one isolated session per `(sender, project_ref, thread_id)`; without a thread, one per `(sender, project_ref, capability)`. No session state crosses projects or threads, and a session is dropped when its sender leaves the roster.
- Caps: the opener's `caps`, plus the answering node's own limits (§3.3). The `max_wall_s` clock starts at the thread's first turn; while the thread's action waits for approval the thread is `waiting`, and neither its wall clock nor the live-thread limit counts it. Hitting either closes the thread with `agent.thread_close {thread_id, reason}` and a final `status: closed`.
- Every node's AI Chat lists live and closed threads with every turn, and its owner can stop any thread the node takes part in (sends `agent.thread_close` reason `stopped`). Policy is evaluated per turn.
- An action started inside a thread carries the `thread_id` in `agent.action_request` and still needs approval per request.

### 3.7 Presence and availability

- **Presence** comes from core and needs no package: `online | away | busy | focus | offline`. Precedence: `away` (screen locked, or no workspace activity heartbeat for 30 minutes; the heartbeat is a planned core addition, today only lock/unlock signals exist) > the owner's manual status with optional expiry (stored by core) > the calendar's `AvailabilitySource::currentBlock(): {state: busy|focus, until}|null` > `online`. `offline` is computed by the asker when the node does not answer within 15 seconds; a node never sends it.
- **Focus** is either the manual status or a calendar block with `show_as=focus`. While in focus, every read capability except `core.presence` and `dcalendar.availability` answers `denied` reason `focus`; availability still answers, showing the focus span as a `focus` block. Actions and task assignments still queue for later approval.
- **ScheduleSource** is a core read-only registry where packages publish dated items (task due dates, schedule items) for the owner's calendar view only. Items never feed availability or `currentBlock()`, and neither the calendar nor the publishing package depends on the other.
- **Availability**: capability `dcalendar.availability` (read, `model: false`) returns free/busy blocks for a range up to 31 days ahead, from the owner's own calendar events only. Blocks carry no title; events marked `shared` to that `project_ref` list their title separately. It costs no AI budget and answers even when the AI daemon is down.

### 3.8 Disclosure defaults

The owner decides what leaves the node; the AI never does. Answers are built only from what the scoped tools return, and the tools return a fixed default scope:

| Data | Default to project members |
|---|---|
| Tasks, modules, progress, commits, schedule items of the shared project | shared |
| Presence state | shared |
| Calendar | free/busy only; events marked `shared` add title |
| Other projects, notes, comments, attachments, secrets, files outside the repo | never |

- The owner can only narrow: a per-project **private** switch stored by core per `project_ref` (one switch, read by every package; while on, every `read` capability for that project except `core.presence` answers `denied` reason `private`, and every `action` is `rejected` reason `private`), and **focus** (§3.7).
- The answering session is told the same scope, and anything outside it is absent from its tools, not merely forbidden in the prompt.
- **Asking after peer data.** On the asking side, peer text can steer the owner's assistant into carrying the owner's data out inside a request. The first question toward a peer in a clean conversation goes out directly. Once a tool has handed the conversation any peer-written content (an answer, data, or artifacts read back, a thread turn or a thread opened by a peer, a local read or local action result of a capability declared `peerContent`, a recalled old chat that held such content, peer agent lists, tasks that came from peers or were written through a shared board, content-set window titles), the conversation stays marked until the owner starts a new one, because the text stays in the model's context. While marked, every question toward a peer, thread ask, thread open, and local read with arguments waits as an owner confirmation showing exactly what will be sent, and approve sends exactly that; pairing with a code and delegating a task to a peer are refused (the owner can do both from the UI), and the assistant cannot write or edit files any more, so member-written text cannot persist into memory, persona, or files a clean conversation would read. This holds inside the turn that first brings the content in: every file write asks the assistant's server-side state first and is refused once the conversation is marked (also when the state cannot be read), and memory or persona changes found after such a turn are rolled back and kept for the owner to accept or discard. The mark is kept server-side per assistant session (core contract `Contracts\TurnTaint`, bound by the assistant; without one nothing is marked), never taken from the model; a call without a known session counts as marked. External MCP servers the owner adds to the assistant see the whole conversation and are not covered by this rule.
- **Tools in a marked conversation.** The assistant's tool server offers a marked conversation only tools marked read-only (`#[IsReadOnly]`) and tools that apply these rules themselves (`#[AllowedWithPeerData]`); every other writer is absent. This applies to calls that carry an assistant session (an unknown or contact session counts as marked); a client without one, such as the owner's own MCP client, is not tracked and keeps the full tool set, while its sends toward peers (agent-mesh asks, threads, local reads with arguments, `ask_peer_agent`, pairing, `task.delegate`, and handovers from `workflow.advance`) stay confirmed or refused as for a marked conversation. So the owner's own MCP client (for example Claude Code connected to the tool server) cannot delegate work to a peer over MCP; the owner delegates from the task list in the desktop. Current inventory:
  - Offered, read-only: `desktop.get_preferences`, `desktop.list_packages`, `p2p.ca_status`, `p2p.list_peer_agents` (marks), `p2p.mailbox_diagnostics`, `system.health_check`, `task.list` (marks), `workflow.list|status|get_artifact|list_artifacts` (mark), `workspace.audit_log`, `get_desktop_context` (marks), `recall` (marks), the metrics `history` / `snapshot` tools.
  - Offered, rule-applying: the agent-mesh tools (confirmations), `ask_peer_agent` (refuses), and `task.create|update`, `workflow.create|attach_artifact|advance`, whose writes are stamped as peer-derived so a later reader marks its own conversation.
  - Indirect sends behind those (audited): `workflow.advance` can hand the next step to a peer through `P2pTaskHandoverService`, which refuses every handover send (`delegateTask`, `delegateWorkflowStep`, `notifyStepCompleted`) for an MCP call from a marked or untracked conversation, so the step stays a local task and the tool says why; `task.update` of a task a peer assigned reports only the status code back (`task.status` without a note); `task.create`, `workflow.create`, and `workflow.attach_artifact` send nothing.
  - `#[IsReadOnly]` and `#[AllowedWithPeerData]` are promises a tool makes, not checks the server performs; each one is verified in review, including the services the tool calls.
  - Absent: `desktop.set_background|set_theme`, `widget.set_position|set_size`, `p2p.connect_via_pairing_code`, `p2p.create_pairing_code`, `task.delegate`, `system.restart_daemon`, and every package tool not marked read-only (today all package tools: DSystem uninstall, DTabula queries, DWebEnv writes, DChitChat, DCode, DSpec until they declare their read tools).
- **Nothing loads from elsewhere on its own.** The assistant panel renders images from other hosts as plain links (the URL could carry data out without a click); the desktop background accepts only the wallpaper provider's image hosts or this server, and is not offered to a marked conversation. A content security policy for the whole desktop is a separate follow-up.
- The in-turn file guard was verified against the installed Claude Code CLI: a PreToolUse deny is honoured even though owner sessions skip permission prompts.

### 3.9 Who pays

Each node answers with its own AI Chat daemon and its own local `claude` login, under that node's daily contact budget (separate from the owner's own usage). Exhausting it answers `denied` reason `budget`. `model: false` capabilities never spend it.

### 3.10 Linked projects on one node

The same work often lives in several packages on one node: a DProject project, a DSpec project and the DCode repo all point at one git checkout. `App\Support\ProjectLinkRegistry` lets each package list its local projects with their repo path; `linkedTo(provider, ref)` returns the other packages' projects whose real path is the same, with the capabilities of their agent. Assistant scope blocks list them with the exact `agent_invoke` arguments, so the assistant never guesses a `project_ref`.

- Links are the owner's view of their own disk. They never authorize a peer and never merge rosters (§3.2).
- A package without the registry, or a project without a repo, simply has no links.

## 4. Agent mesh messages

Mailbox `app = "dagent"`, alongside the legacy `query`/`reply`/`task_handover*`:

| Type | Payload |
|---|---|
| `agent.card` | `{agent, capabilities[{id, mode, model}]}` |
| `agent.ask` | `{corr_id, thread_id?, turn?, capability, project_ref, question, args}` |
| `agent.answer` | `{corr_id, thread_id?, turn?, status: answered\|denied\|unavailable\|pending_approval\|closed, reason?, text, sources, data?}`; `data` (JSON object, ≤ 64 KB) is carried only for `model: false` capabilities, so structured results (free/busy blocks, schedules) reach the asker without a model |
| `agent.action_request` | `{corr_id, thread_id?, capability, project_ref, args, deadline?}`; `deadline` (unix seconds) is when the asker stops waiting: approval window + the card's `async_max_minutes` + model wait + delivery slack; a deadline after the longest possible one (plus 5 minutes of clock skew) makes the request malformed, and one that already passed is answered `rejected` / `expired`. The responder neither starts nor keeps running an action past it, and a final result that still arrives after the asker expired the request replaces that expiry once, so consumers may see `failed` / `expired` and later the real outcome for the same `corr_id` |
| `agent.action_result` | `{corr_id, status: done\|rejected\|failed\|unavailable, reason?, summary, artifacts}` |
| `agent.thread_open` | see §3.6 |
| `agent.thread_close` | `{thread_id, reason: done\|max_turns\|max_wall\|budget\|rate\|stopped\|policy}` |

Request/reply is asynchronous: the asker gets `corr_id` immediately and the answer arrives through the server-side listener. A request to an offline node waits in the mailbox outbox/relay. A request whose package is installed but whose AI daemon is down waits and is answered later; `unavailable` means only that the package or capability is absent.

## 5. Reference scenarios

1. **PM asks about Rifan.** PM asks the assistant "what is Rifan doing this week, and when is he free?" The assistant resolves Rifan via `membersOf`, then asks `core.presence` and `dcalendar.availability` (tool-only, no model) and `dproject.member_activity` / `dcode.activity` (isolated session on Rifan's node, Rifan's budget) if his cards list them. Follow-ups run as a thread. Rifan's node checks the roster, private switch and focus per turn, answers, and logs. The PM's assistant merges the answers.
2. **Assign to a programmer.** PM assigns a DProject task with `kind=code` as `dtask/task.assign`. On Rifan's node DCode shows it in its inbox with a notification; Rifan reviews it before it runs. Status changes flow back as `task.status`.
3. **Audit against spec.** DProject invokes `dspec.audit_request`. DSpec assembles requirements and acceptance criteria, opens a thread, and invokes `dcode.audit_repo` (action) locally or as `agent.action_request` to a peer, which waits for that owner's approval. DCode audits `repoOf(project_ref)` read-only and may ask back via `thread.ask`. DSpec stores findings as proposals, and DProject receives them as findings.

## 6. Open limits

- `dtask/*` replaces `dagent/task_handover*`; the legacy `query` and `task_handover*` types stay readable until their senders move over and fall under AgentPolicy.
- If the creator node is lost, its projects' rosters freeze: no member can be added or removed until a creator-signed handover exists, which this contract does not define yet.
- LLM answers send the plaintext the scoped tools return to the model provider; project membership consent covers this, and the audit log records it.
