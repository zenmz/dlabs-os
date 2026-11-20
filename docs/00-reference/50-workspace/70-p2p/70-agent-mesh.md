# Agent Mesh (core contracts)

The Laravel-side core contracts that let package agents talk across nodes over the kernel mailbox: project roster, audit log, and the owner's overrides. Read before touching `app/AgentMesh/` or any `droster`/`dagent` agent traffic. The full planned contract, including the parts not built yet, is [`../../../10-planning/40-agent-mesh.md`](../../../10-planning/40-agent-mesh.md); requirements are in the `dlabs-os` SRS.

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
