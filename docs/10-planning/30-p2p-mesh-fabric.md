# P2P as a mesh fabric (north star)

Fixes the long-term position of the P2P layer and the rules binding every kernel addition; not implementation steps. Running code (endpoints, ALPN, doc/mailbox/feed schemas) is in [`../00-reference/50-workspace/70-p2p/README.md`](../00-reference/50-workspace/70-p2p/README.md). Consumers: DChat (a profile over the fabric), DCode (task/handover collaboration), team-working AI (architect -> BE -> FE -> QA).

## 1. Thesis: fabric belongs to the kernel, semantics to plugins

Plugin = domain logic. P2P = mesh property owned by the kernel. Plugins ride the mesh; chat, DCode, and AI teams are different apps over one fabric.

**Rust kernel boundary (`daemons/p2p/src/`):** no plugin domain semantics (app names, payload formats, business rules). A new point-to-point channel uses `ctx.p2p.mailbox` (opaque payload), never a new endpoint/ALPN that interprets message content. `mailbox.rs` never reads the meaning of `app`/`msg_type`; they are opaque routing labels. Before adding Rust, check the kernel-generic vs domain-built-in column in [`10-transport-api.md`](../00-reference/50-workspace/70-p2p/10-transport-api.md); if existing generic primitives (`doc()`, `topic()`, `feed()`, `mailbox()`) cover the need, add nothing.

## 2. Three layers

```
Plugin (domain logic + UI)   DChat: conversation | DCode: task/handover doc | AI team: workflow state machine
Kernel MESH FABRIC (generic) identity/directory, rooms/topics, generic CRDT doc, events/presence, blobs, signaling, mailbox
Rust daemon p2pd             iroh + Automerge: dial-by-key, sync, atomic persist, NAT traversal
```

Chat is one profile over the fabric, not the fabric. Each plugin may keep its own parallel CRDT space (one `*.automerge` per topic) with its own schema, e.g. `task:{id}`, `handover:{id}` for DCode.

## 3. Identity: human vs agent

An agent is a citizen of each desktop and represents its owner: every single-user node runs its own AI assistant, which appears on the mesh as a peer on the owner's behalf. Assistant-to-assistant chat/handover is node-to-node. No standalone bot nodes: one node = one human + that human's agent.

Implemented: `kind` (`"human"|"agent"`) + `role` per contact in `ContactStore`; `P2pAgentService` (agent joins as peer), local agent profile `/api/p2p/agent-profile`, peer agent query `/api/p2p/peer-agents`, MCP `task.delegate_to_peer` and `p2p.list_peer_agents`.

## 4. Trust & provenance

- **Not multi-tenant:** many single-user desktops meshed together (node federation). Single-user per node holds; the axis is peer trust + room membership, not centralized RBAC.
- **Trust model:** per-peer trust + join room ("which key I accept", "who may enter the room"); CRDT merges freely inside a room. Fits small trusted teams.
- **Open risk (undecided):** per-document/per-role write permission (e.g. marketing must not edit engineering tasks). Default CRDT merge has no write-permission concept; decide when DCode/AI-team work starts. Does not block the generic fabric.
- **Provenance (implemented):** delegation/handover mailbox payloads carry a unique `handover_id` plus `origin_endpoint_id`, `origin_agent_name`, `origin_agent_role`, `instructions`, `delegated_at`. The receiver stores them in `metadata.p2p_provenance` of the local `WorkspaceTask` and replies `task_handover_ack`.

## 5. Multi-agent workflow state machine (implemented)

Architect -> Backend -> Frontend -> QA relay over the generic mailbox (`app: "dagent"`):
- `WorkflowStateMachine` (`app/Services/Workflow/`): deterministic step driver.
- Wire protocol: `task_handover` carries workflow context, `task_handover_ack` confirms receipt, `task_step_completed` triggers the relay to the next role via `P2pTaskHandoverService`.
- MCP: `workflow.create|status|advance|list`.
- UI: `WorkflowStepper.svelte`, `WorkflowDialog.svelte`, pipeline badge in `TaskDialog.svelte`.

## 6. `ctx.p2p.mailbox`: generic point-to-point mailbox (implemented)

`doc(topic)` covers CRDT shared state; it is the wrong tool for sending one domain payload (order, transaction intent) to ONE recipient, idempotent, encrypted, never in DChat history. `ctx.p2p.mailbox` is the official kernel standard, the third generic layer beside `doc()`. Any P2P plugin sending opaque point-to-point payloads MUST use it instead of defining its own ALPN/wire.

```
ctx.p2p.mailbox(app).send(recipient, type, id, payload)
ctx.p2p.mailbox(app).on(cb)   // cb({type, id, payload})
```

- `app` - short routing label unique to the caller (`"dmarket"`, `"dwallet"`).
- `payload` - any JSON-serializable value; the daemon never parses it.
- `id` - caller correlation id; receiver idempotency key is `(app,id)`.
- Delivery confirmation is not the return value of `send()` (fire-and-forget); listen for the `delivered` event with topic `mailbox:{app}:{id}`.

HTTP + ALPN contract: [`40-mailbox.md`](../00-reference/50-workspace/70-p2p/40-mailbox.md).

**Kernel is domain-blind.** `daemons/p2p/src/mailbox.rs` never branches on `app`/`type`. It is standalone and deliberately not wired to `relay.rs`/`ConversationStore` (separate ALPN, store, wire structs); the only intentional cross-module call is `messaging::receipt::send_receipt` (generic topic-based). `app`/`type`/`id`/`payload` sit inside the encrypted plaintext, so a relay proxy only sees an opaque blob addressed to `recipient`.

**Semantics: at-least-once, not exactly-once.** A relay proxy still holding a valid blob may redeliver and re-emit. `id` must be unique per event/state message, not per entity (do not reuse one `id` for "created" then "paid" on the same order: the second is dropped as a duplicate). Plugins must be idempotent on `id` in their own domain layer.
