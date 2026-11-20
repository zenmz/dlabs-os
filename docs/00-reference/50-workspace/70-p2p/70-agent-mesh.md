# Agent Mesh (core contracts)

The Laravel-side core contracts that let package agents talk across nodes over the kernel mailbox: project roster, agent registry and cards, asynchronous agent requests, the policy that answers peers, approvals, audit log, and the owner's overrides. Read before touching `app/AgentMesh/` or any `droster`/`dagent` agent traffic. The full planned contract, including the parts not built yet, is [`../../../10-planning/40-agent-mesh.md`](../../../10-planning/40-agent-mesh.md); requirements are in the `dlabs-os` SRS.

## Layout

- Code lives in `app/AgentMesh/`, wired by `App\AgentMesh\AgentMeshServiceProvider`. The provider is not in `bootstrap/providers.php` yet; tests register it in their setup. The only agent-mesh code reachable from the live app is the legacy gate in two existing listeners (see Legacy traffic), and it does nothing while `config('agent_mesh.enabled')` (`AGENT_MESH_ENABLED`, default false) is off.
- Its listeners live in `app/AgentMesh/Listeners/`, not `app/Listeners/`, so Laravel event auto-discovery never registers them a second time; the provider registers each one once on `P2pInboundEvent`.
- Core never imports a package: packages publish rosters and register through these services in their provider `boot()`.

## Project identity

`App\AgentMesh\ProjectRef` is `{provider, uid, creator}`. `creator` is the creator node's `endpoint_id` (64 hex) and part of the identity, so the same `provider`/`uid` under another creator is another project. `provider` (≤ 64) and `uid` (≤ 128) must be valid UTF-8 without control characters. `key()` = `sha256(json_encode([provider, uid, creator]))` and is the primary key wherever a project is stored. Every field of a peer payload is type-checked (`is_string`) before use; a non-string never reaches a cast.

## Roster (`droster`)

`App\AgentMesh\Roster\ProjectRoster` stores one roster per project in `agent_rosters` and answers `isMember`, `sharedProjects`, `membersOf`, `repoOf`. AgentPolicy reads only this table; a field any member can write into a shared CRDT doc is never membership.

| Rule | Where |
|---|---|
| Wire: mailbox `app = "droster"`, type `roster`, payload `{project_ref, version, title, repo_hint, members[{endpoint_id, display_name}]}`, id `roster:{project_key}:{version}` | `ProjectRoster::publish()` |
| Only the creator publishes: `publish()` throws unless this node's `endpoint_id` equals `project_ref.creator` | `publish()` |
| Recipients = current members plus every endpoint the new version removes, so a removed node learns it is out | `publish()` |
| Accepted only when the verified frame `sender == project_ref.creator` (no trust-on-first-use) and `version` is greater than the stored one; the list is replaced whole | `receive()` via `HandleRosterMessage` |
| The creator always counts as a member | `AgentRoster::memberIds()` |
| `sharedProjects(x)` = rosters listing both `x` and this node | `sharedProjects()` |
| Malformed or non-creator rosters are dropped and written to the audit log (`kind = roster`, `decision = dropped`, `summary` = cause); stale versions are dropped silently. A crafted payload never makes the listener throw, so it cannot break the `p2p:listen` stream or its inbox drain; database errors (`QueryException`, `PDOException`) do propagate, so the frame stays un-acked and is replayed | `HandleRosterMessage` |
| Every store dispatches `RosterChanged{project, added, removed}` | `ProjectRoster` |

Limits:

- At most 500 members per roster; members must be 64-hex endpoint ids (duplicates collapse). `title` ≤ 255, `repo_hint` ≤ 512, `display_name` ≤ 120 characters; the publisher cuts to these before sending, the receiver cuts again.
- `publish()` returns the recipients whose send failed in `failed`; it does not retry them (an offline recipient is already covered by the mailbox outbox; a failed send means the local daemon refused it).
- Store and version bump run in a transaction retried up to 5 times on `database is locked`.
- If the creator node is lost, that project's roster freezes; there is no creator handover yet.
- If the creator's database is reset, its versions restart at 1 and members drop them as stale until the version passes the old one.

## Agent registry and cards

`App\AgentMesh\Registry\AgentRegistry` (singleton) holds one `AgentCard{agent, label, capabilities[]}` per package, registered in the package provider `boot()`. A `Capability{id, mode: read|action, model, description, input_schema, handler}` has id `{agent}.{name}` and must belong to its card's agent; `model: false` means the handler answers without an LLM. Registering the same agent again replaces its card. Capability handlers are closures run on this node; they are never registered into `McpToolRegistry`.

- `invoke(id, args, Caller, corrId?, question?)` returns `AgentResult{status, corr_id, result?, reason?}`: `unavailable` for an unknown id, `answered` (read) or `done` (action) for a plain return, `failed` when the handler throws, and whatever `AgentResult` the handler returns (e.g. `pending` while it waits). `Caller` is `owner()` or `peer(endpoint, project_ref, thread_id?)`.
- `fingerprint()` hashes what peers see (agent, capability ids, modes, model flags).
- `Mesh\AgentCardAnnouncer` sends `dagent/agent.card {agent, capabilities[{id, mode, model}]}` to every member of every roster that lists this node: to newly added members on `RosterChanged` (to all members when this node itself was added), and to everyone through `announceAll()` when `announceIfChanged()` sees a new fingerprint (`agent:announce`, or `--force`). Only a full announcement that reached every peer records the state (Setting `agent_mesh_announced_cards`: fingerprint and agents); until then every announcement, including the per-roster subset, also sends an empty card for each agent of the last recorded state that is gone. The roster-change announcement runs after the roster is stored; its failure is reported and never affects the roster. Card message ids carry a ULID, so a card that changes back is not dropped as a duplicate.
- `Mesh\PeerCards` (`agent_peer_cards`) keeps cards only from senders that share a project (`HandleAgentCard`); others are dropped and audited `not_member`. An empty capability list removes that agent; at most 32 agents and 64 capabilities per peer are kept. When a roster change leaves a peer with no shared project, its cards are forgotten. Peer cards are for display and selection only, never authorization.

Not built yet: the core card `core` with `core.presence`; announcing on boot (today: on roster change and `agent:announce`); the scoped MCP tools factory on a card; `label` through `t()`; ordering of cards (a late older card can overwrite a newer one until the next announcement).

## Asking a peer

`Mesh\AgentMeshClient::ask(peer, capability, project_ref, question, args, thread_id?, turn?)` and `requestAction(...)` answer `unavailable` locally, sending nothing, when the peer's card lacks the capability or lists it with the other mode. Otherwise they store a row in `agent_outbound`, send `agent.ask` / `agent.action_request` (mailbox id `ask:{corr_id}` / `action:{corr_id}`), and return `pending` with the `corr_id` at once; a send the local daemon refuses returns `failed`.

`HandleAgentReply` audits (within the per-sender cap for dropped traffic) malformed replies (`kind = reply`, `decision = dropped`, `summary = malformed`) and replies that match no outbound row of that sender (`summary = unmatched`). It applies `agent.answer` / `agent.action_result` only when the `corr_id` is known, the verified `sender` equals the row's recipient, the status belongs to that message type, and `reason` (if any) is a fixed code. `pending_approval` is accepted only for an action row and updates it without finishing it. The first final reply sets `answered_at` and dispatches `Events\AgentResultReceived{corr_id, status, reason, result, from}`; a throwing listener is reported and never undoes the stored result. Later replies for the same `corr_id` are ignored. Answer text is cut to 20000 characters; an optional `data` JSON object (≤ 64 KB) is kept in the row's `result.data` and in the event's `result['data']`. A `data` that is a list, not an object, or larger than 64 KB, more than 20 `sources`, a source above 500 characters, or action artifacts above 200 KB encoded drop the reply.

## Answering peers (AgentPolicy)

`Listeners\HandleAgentRequest` passes every `agent.ask` / `agent.action_request` to `Inbound\InboundRequests`. The listener never throws for a crafted payload; database errors propagate so the frame is replayed.

1. **Parse.** `corr_id` (8-64 of `[A-Za-z0-9-]`), `capability`, `project_ref`, `question` (ask, ≤ 4000), `args` (object, ≤ 64 KB encoded), optional `thread_id`/`turn`. Arg keys starting with `_` are reserved for core and stripped. Malformed → dropped, audited `malformed`.
2. **Unknown sender** (not in the contact directory) → dropped without a reply, audited `denied`. An unreadable contact directory throws instead, so the frame is replayed rather than the sender taken for a stranger; database and local-daemon errors (`ConnectionException`, `RequestException`) propagate the same way. Audit rows for dropped traffic are capped at 30 per sender per hour (also for rejected rosters).
3. **Idempotency.** `agent_inbound` is unique on `(sender, corr_id)`; a redelivered request gets its stored reply again and nothing reruns.
4. **`AgentPolicy::preflight()`**, before anything is stored: 6 requests per minute per peer across all sessions, refusals included → `rate`; `deny` override → `blocked`. These two are answered and audited (capped) without an `agent_inbound` row. Then **`AgentPolicy::decide()`**, in order: not in the roster of `project_ref` → `not_member`; 20 actions and 20 task assignments per member per day → `rate` (`Policy\MeshRateLimits`); capability absent here or with the other mode → `unavailable`; private switch → `private` (except `core.presence`); focus (`Contracts\FocusState`) → `focus` for reads other than `core.presence` and the reads a package declared with `PolicyGates::focusExempt()` (core never names a package capability); repo rule; package gate → `package_gate`; model capability with an exhausted `Contracts\ContactBudget` → `budget`. Reads are allowed, actions are queued.
5. **Repo rule** applies to capabilities a package marks with `PolicyGates::readsRepo()`. The local path is an owner-confirmed binding (`Policy\RepoBindings`, `agent_repo_bindings`: project_key, path, `repo_hint` at confirmation). The resolver (`Contracts\LocalRepoResolver`, default `Policy\GitRemoteRepoResolver`, which compares remotes in `.git/config` of every core `projects.path` and every `CodeRootRegistry` root) only suggests. Until the owner confirms, and again whenever the roster's `repo_hint` differs from the one confirmed, or the path is gone, the answer is `repo_unlinked`, never `unavailable`, so a project creator cannot point a member's agent at an unrelated local repo. Reads ignore and drop any `repo` the caller names and get the bound path as `args._repo_path`; an action whose `args.repo` is not a string or names another remote than `repoOf` is `repo_mismatch`.
6. **Reply.** Refusals answer `denied` (`agent.answer`) or `rejected` (`agent.action_result`) with the reason; queued actions answer `pending_approval`. Every decision is audited with its reason. A refused request keeps no question or args (row and audit), and its audit row goes through the per-sender cap. Only real strings from the handler reach the peer (`Inbound\ResultFields`): a non-string `text`/`summary` is sent as a fixed "no text" message, never an encoded structure; `tools` and `sources` keep strings only. For a `model: false` capability an answered reply also carries the handler's `data` when it is a JSON object of at most 64 KB (lists and oversized values are left out); model capabilities never send `data`.

Reads run through `AgentRegistry::invoke()` with `Caller::peer(...)`. A `model: true` read waits in `agent_inbound` (`queued_model`) while no `Contracts\IsolatedAnswerer` is bound or while the handler throws `Policy\AnswererUnavailable`; `InboundRequests::retryQueued()` answers it later and checks the contact budget again at that moment. `AgentRegistry::invoke()` lets `AnswererUnavailable` propagate (every other throwable becomes `failed`), so a daemon that stays down keeps the request waiting however often it is retried. A handler that keeps failing is answered `unavailable` after 3 runs. Session keys and the model call itself belong to the bound answerer.

Packages may only tighten: `PolicyGates::gate(capability, fn (PolicyRequest) => bool)` refuses with `package_gate` and never sees a request core refused.

## Approvals

`Inbound\ApprovalQueue` lists `pending_approval` rows. `approve()` claims the row atomically (a double click runs once), re-checks the deny override, the roster (`not_member` when the sender left), the private switch, and the repo binding of repo-scoped capabilities, issues a token bound to `(sender, corr_id, capability, sha256(args))` valid 24 hours (`Policy\ApprovalTokens`, stored hashed in `agent_approvals`), and consumes it to run the action once. An approved action whose handler throws `AnswererUnavailable` waits as `approved_waiting`; `retryApproved()` runs it again without a new token. `reject()` answers `owner_rejected`. `expire()` rejects rows older than 7 days (`expired`) and rows whose sender left the roster (`not_member`). The audit entry keeps the policy `decision` (`queued`) and adds `owner_decision` and `result`.

## Owner API

`AgentMeshController` under `api/agent-mesh/*` (`browser.origin`, CSRF-exempt like `api/p2p/*`), routes in `app/AgentMesh/routes.php`: `GET queue`, `POST queue/{corr_id}/approve|reject {sender}`, `GET audit?sender=&capability=&decision=&thread_id=&limit=`, `PUT overrides/{endpoint_id} {deny}`, `PUT private {project_ref, private}`, `GET repo-bindings` (each roster's `repo_hint`, bound path, suggested path), `PUT repo-bindings {project_ref, path}` (confirm; the path must be a directory), `DELETE repo-bindings {project_ref}`. Errors use `ApiMessage` keys `agent_mesh.*`.

## Legacy traffic

`dagent/query` (assistant widget) and `dagent/task_handover` (`HandleAgentTaskHandover`) carry no `project_ref`. While `agent_mesh.enabled` is off, `AgentPolicy::decideLegacy()` admits everything, so both paths behave as before the mesh. When on, it admits a known contact only when it is not denied, is under the per-minute limit, and shares at least one project with this node; a refused query gets a fixed refusal reply without any AI session, a refused handover creates no task. Refusals are audited through the per-sender cap (`legacy_query`, `legacy_handover`).

## Task inbox (`dtask`)

`Tasks\TaskInbox` carries work assigned to a person on another node: `task.assign`, `task.ack`, `task.reject`, `task.update`, `task.unassign`, `task.released`, `task.status`. `Listeners\HandleTaskMessage` routes `dtask` frames; a crafted payload never throws, database and local-daemon errors do, and so does `Tasks\TaskHandlerFailed` when both the kind's handler and the core fallback fail (the new task is rolled back and not acked, so the frame is replayed). Every `dtask` message passes `preflight()` (per-minute limit, `deny`) first.

- **Assigner side.** `assign(assignee, project_ref, task_ref, kind code|spec|general, title, description?, due?, repo_hint?, assigned_by_name)` sends `task.assign` with `assigned_by` = this node and keeps a row in `agent_task_outbox`; `update()` and `unassign()` carry a rising `seq` and the task's `project_ref`; assigning again after a rejection or release resets the row. `GET api/agent-mesh/tasks/outbox` lists this side with each task's last status, rejection, or release. Replies from the assignee are applied only when the row's assignee sent them: `task.ack` (records `accepted_by_app`), `task.reject` (fixed reason), `task.status` (status vocabulary `todo|in_progress|review|blocked|done|cancelled`, rising `seq`, none after unassign), `task.released`. Once the row is `unassigned` or `released`, only `task.released` is still applied. Each applied reply dispatches `Events\TaskEventReceived{type, task_ref, assignee, payload}` for the package that tracks the task; a throwing listener is reported.
- **Assignee side.** A malformed `task.assign`, or one whose `assigned_by` is not the sender, is dropped and audited without a reply. Then `preflight()` (`rate`, `blocked`), the contact directory, and `decideMember()` (`not_member`, 20 assignments per member per day) answer `task.reject` with the reason. The private switch, focus, and a `repo_hint` that differs from `repoOf` never refuse a task. A task lands in `agent_task_inbox` (unique on `(project_key, task_ref)`) in state `review`, goes to the handler registered for its `kind` (`registerHandler(kind, TaskKindHandler)`; a throwing handler falls back), or to `Tasks\CoreTodoHandler`, which keeps one core `WorkspaceTask` card per task (`metadata.p2p_task_ref` and `p2p_task_inbox_id`, reused on reopen). The assignee gets `task.ack {accepted_by_app}` and the workspace an `Events\AgentInboxChanged` broadcast (`agent-mesh` channel) for the desktop notification. Nothing runs before the owner reviews: `accept()` is the approval (and reports `todo`), `reject()` answers `owner_rejected`.
- **Idempotency and handover.** A second `task.assign` from the assigner of record is only re-acked, or answered with the stored `task.reject` reason when the task was rejected. From another sender it is a handover only when that sender is `project_ref.creator` (applied at once) or the owner confirms it (`pending_handover`; declined → `handover_refused`, unconfirmed after 7 days → `expired`, swept). At confirmation the age, `preflight()`, and roster of the new sender are checked again. A newer pending handover from another sender replaces the older one, which gets `handover_refused`; a creator handover clears a pending one the same way. A handover keeps the content, sends `task.released {new_assigner}` to the previous assigner, acks the new one, and starts that sender's `seq` fresh. A `task.assign` after `task.unassign` from the assigner of record or a valid handover reopens the task.
- **Order.** Only the assigner of record, still in the roster, may send `task.update`/`task.unassign` (looked up by `task_ref`, and by project when the message names one); each is applied only when its `seq` is greater than the last applied for `(task_ref, sender)`. Handlers report local changes through `reportStatus(task, status, progress?, note?)`, which sends nothing after `task.unassign` or `reject()`. The core card reports the owner's status edits (editing the card's status counts as accepting the review) (`todo`, `in_progress`, `done`, and `archived` as `cancelled`); the handler's own writes to the card are quiet.
- **Repo.** `repoFor(task)` returns the owner-confirmed binding of the project (see the repo rule) or null, in which case the task waits unlinked until the owner links it.
- **Owner API.** `GET api/agent-mesh/tasks`, `POST tasks/{id}/accept|reject`, `POST tasks/{id}/handover {confirm}`.

## Threads

`Threads\AgentThreads` keeps multi-turn discussions in `agent_threads` (unique on `(opener, thread_id)`, so two openers may use the same id; `role` opener or participant; a lookup by id prefers the thread whose opener is the sender; inbound rows carry `agent_thread_id`) and `agent_thread_turns` (per thread row).

- **Open.** `open(project_ref, participants['agent@endpoint'], topic, caps{max_turns ≤ 100, max_wall_s ≤ 86400}, materials_ref?)` stores the thread and sends `agent.thread_open` to every participant endpoint. A participant counts each open against the sender's per-minute limit before storing anything, then stores it only when the opener and this node are in the roster and this node is listed; otherwise the open is dropped and audited.
- **Turns.** `ask(thread_id, peer, capability, question)` sends the next numbered turn through `AgentMeshClient`. `InboundRequests` admits a turn only from a sender this node accepts in that thread (the opener and listed participants on a participant, listed participants on the opener), only when the request's `project_ref` is the thread's project, and only with a positive turn number higher than that sender's last (a question with a `thread_id` and no `turn` is malformed); otherwise it is dropped and audited (`not_participant`, `wrong_project`, `stale_turn`). A `thread_id` it never saw opened is treated as no thread. Policy runs on every turn; `rate` or `budget` inside a thread answers `closed` with that reason and closes the thread.
- **Caps** are enforced by every participant: the turn after `max_turns` and any turn past `max_wall_s` answer `closed` and send `agent.thread_close`. The wall clock starts at the first turn.
- **Waiting.** Each queued action of the thread increments `pending_actions`; while it is above zero the thread is `waiting`. A question turn arriving then passes `preflight()` and the roster check first and is then held (`agent_inbound.state = held`, no reply, the asker keeps `pending`), at most one per sender per thread (more are dropped, audited `held_limit`). When the last pending action is decided one held turn is answered (caps checked again), and the sweeper answers the rest one per thread per run. Whenever a thread closes, for any reason, its held turns are answered `closed` (`Events\ThreadClosed`), with the sweeper as backstop. Waiting time does not count against the wall clock; a waiting thread counts against the limit of 3 live threads per opener only while it holds a turn (a further live open is closed with `rate`). `closeExpired()` closes threads past their wall clock.
- **`thread.ask`** is a core capability implicit in every thread and never on a card: a participant asks the opener back, and the opener's node answers through the resolver its package registered in `Threads\ThreadMaterials::register(prefix, resolver, model)` for the `materials_ref` prefix (`{prefix}:...`), only from that thread's materials and under the opener's budget. The private switch and focus are checked first (`denied`), and, for a resolver that uses a model, the contact budget (`closed` reason `budget`). No resolver answers `unavailable`.
- **Close.** `close(thread, reason)` with `done|max_turns|max_wall|budget|rate|stopped|policy` notifies the other side; `stop(id)` is the owner's button (`stopped`). A close from anyone not in the thread is ignored.
- **Sessions.** `Threads\SessionKey::for(Caller, capability)` gives one key per `(sender, project_ref, thread_id)`, or per `(sender, project_ref, capability)` outside a thread; the bound answerer uses it.
- **Monitor.** `RecordThreadReply` stores each answered turn on the opener's node (text through `ResultFields`). `GET api/agent-mesh/threads?state=`, `GET threads/{id}` (with turns), and `POST threads/{id}/stop` serve the thread monitor; `id` is the local row id.

## Sweeper

`Sweeper\AgentMeshSweeper::tick()` (also `php artisan agent:sweep`) runs, each step isolated so one failure does not stop the rest: after 10 minutes, put rows stuck in `deciding` (claimed, not yet run) back to the owner, rows stuck in `answering` back to the model queue, and end rows stuck in `running` (an action that may have started) as `failed`, so nothing runs twice; expire queued actions (7 days, or sender left the roster); retry waiting model reads and `approved_waiting` actions; resend replies stored but not sent (`agent_inbound.reply_sent_at` null for over a minute); close threads past their wall clock; expire unconfirmed task handovers; prune used or old approval tokens; prune the audit log (older than 90 days, then beyond 100000 rows; entries carrying an owner decision are kept). Run one sweeper process at a time; retries also claim each row with an atomic state change, so an overlapping sweep skips rows another one took. Calling it from the `p2p:listen` loop every 60 seconds is part of the deploy step.

## Audit log

`App\AgentMesh\Audit\AgentAuditLog` writes `agent_audit_log`: time, sender, `project_key` plus `project_provider`/`project_uid`/`project_creator`, `thread_id`, `corr_id`, `kind`, capability, input (cut to 4000 characters), decision, reason, `owner_decision`, `result`, summary, tools, cost. It is local and never synced. `(sender, message_id)` is unique (`message_id` = `{app}:{id}`, null when the frame has no id), so a redelivered message lands once. `decision` and `reason` are the policy outcome and are never overwritten; `complete()` adds later stages (`owner_decision`, `result`, summary, tools, cost) to the latest entry for `(sender, corr_id)`.

## Owner overrides

| Store | Table | Contract |
|---|---|---|
| `Policy\ContactOverrides` | `agent_contact_overrides` | `deny` per contact only; there is no `allow` |
| `Policy\PrivateProjects` | `agent_private_projects` | one private switch per `project_key`, read by every package |

## Refusal reasons

`App\AgentMesh\RefusalReason` holds the fixed codes carried in `reason`: `not_member`, `blocked`, `private`, `focus`, `budget`, `rate`, `package_gate`, `repo_mismatch`, `repo_unlinked`, `owner_rejected`, `expired`, `handover_refused`.

## Tests

`tests/Feature/AgentMesh/` (Core suite).
