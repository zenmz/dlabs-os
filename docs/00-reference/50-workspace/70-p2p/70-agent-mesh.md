# Agent Mesh (core contracts)

The Laravel-side core contracts that let package agents talk across nodes over the kernel mailbox: project roster, agent registry and cards, asynchronous agent requests, audit log, and the owner's overrides. Read before touching `app/AgentMesh/` or any `droster`/`dagent` agent traffic. The full planned contract, including the parts not built yet, is [`../../../10-planning/40-agent-mesh.md`](../../../10-planning/40-agent-mesh.md); requirements are in the `dlabs-os` SRS.

## Layout

- Code lives in `app/AgentMesh/`, wired by `App\AgentMesh\AgentMeshServiceProvider`. The provider is not in `bootstrap/providers.php` yet, so none of it runs in the live app; tests register it in their setup.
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

`HandleAgentReply` audits malformed replies (`kind = reply`, `decision = dropped`, `summary = malformed`) and replies that match no outbound row of that sender (`summary = unmatched`). It applies `agent.answer` / `agent.action_result` only when the `corr_id` is known, the verified `sender` equals the row's recipient, the status belongs to that message type, and `reason` (if any) is a fixed code. `pending_approval` is accepted only for an action row and updates it without finishing it. The first final reply sets `answered_at` and dispatches `Events\AgentResultReceived{corr_id, status, reason, result, from}`; a throwing listener is reported and never undoes the stored result. Later replies for the same `corr_id` are ignored. Answer text is cut to 20000 characters; more than 20 `sources`, a source above 500 characters, or action artifacts above 200 KB encoded drop the reply.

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
