# Widget: AI Chat (`ai-chat`)

Floating AI chat panel; talks to Claude through the persistent `aichatd` daemon. Read when touching this widget, the P2P contact answer path, or `recall`. Widget contract: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).

## Layout

`manifest.json` + Laravel backend; `frontend/` (`main.js` panel/overlay, `AiChat.svelte` + store); `daemon/ai-chat/` (Python `aichatd`, see [`daemon/ai-chat/README.md`](daemon/ai-chat/README.md)). Daemon runtime artifacts: `storage/daemons/ai-chat/` (gitignored).

## Surface

One `panel` surface, `kind: overlay` (`position:fixed`, floating bottom-center of the desktop). `apiBase: /api/ai-chat`. Full declaration in `manifest.json`.

## Embedded chat (`ctx.assistant`)

Surface `assistant` (`kind: embed`, `provides: assistant`) mounts the same `AiChat.svelte` with `embedded` and `scope` props; another package opens it with `ctx.assistant.mount(el, {scope: {provider, ref, label}, focus, onTurnEnd})`; `focus` goes with each turn of that panel (not part of the session key), `onTurnEnd` runs after each reply. Embedded: always open, no Settings button, no agent toasts (the overlay already shows them), history limited to that scope. Sessions carry `scope` in `chatStore.js` (`activeByScope` holds the open chat per scope, `activeSessionId` stays the overlay's); a scoped chat picked from the overlay history keeps sending its scope. The scope is pinned to `ai_chat_sessions.scope` at the first scoped send (`AiChatService::bindScope`/`storeScope`); a later send naming another scope, or scoping a chat that already ran unscoped, is 422, and a send without scope keeps the pinned one. `AgentTurnTaint::scope()` answers `AssistantScopeRegistry::current()` for MCP requests by the `X-AiChat-Session` header, so app tools stay inside the chat's scope. A block with `peer_content` sets `peer_data_at` before the turn. The backend turns `scope` into a context block via core `AssistantScopeRegistry`, put in front of the owner's text for that turn only (`AiChatService::withScope`; the daemon fixes `append_prompt` at connect), while `ai_chat_messages` logs the owner's text alone. Unknown provider or ref: 422 before `aichatd`. Scope adds no tools: the taint rules and the tool set are the same as any chat.

## Backend

`widgets/AiChat/` (scanned by `WidgetManager`, auto-registered via `AiChatServiceProvider`):

| Part | Detail |
|---|---|
| Route | `api/ai-chat/*` (`routes.php`), controller `Http/Controllers/AiChatController` |
| Service | `Services/AiChatService`: calls `aichatd` over loopback TCP **synchronously** (no async job, no CLI shell-out). Uses `App\Services\AiConfigService` for AI settings |
| Model menu | `GET api/ai-chat/models` → `AiChatService::models()`: the Claude CLI's list via `aichatd` `GET /v1/models` (cached 10 min), else `providers.claude.models` from the AI settings; `default_model` is `providers.claude.default_model`. Nothing is hardcoded; a pick no longer offered is sent as the default (`acceptedModel()`) |
| Model | `Models/AiChatSession` + migration `ai_chat_sessions` (`started` column = session already has a CLI transcript) |

**Dependency boundary:** widget→core only; deleting `widgets/AiChat` leaves core booting.

## One message flow

```
Browser (AiChat.svelte) → POST /api/ai-chat/* (Laravel, AiChatController)
   → AiChatService → TCP loopback 127.0.0.1:3037
      → aichatd (Python, ClaudeSDKClient) → claude CLI
```

The browser never touches the daemon directly. Endpoints, secret, manual run: [`daemon/ai-chat/README.md`](daemon/ai-chat/README.md).

## P2P contact path (isolated session container)

Sessions answering P2P contacts run in an isolated session container: no filesystem tools, no local MCP, no access to the owner's memory (prevents prompt injection by outside parties). Implemented in `AiChatService::answerContact`.

`dagent/query` questions (`Listeners/HandleAgentQuery`) and DChat proxy replies (`Listeners/HandleDelegateProxyReply`) are answered by `AiChatService::answerContact`, never `sendMessage`:

- Sent to daemon route `POST /v1/sessions/{id}/isolated-messages` with only `text`, `started`, `append_prompt`. The daemon decides model (`haiku`), `--max-budget-usd`, no tools/MCP/settings/CLAUDE.md/auto-memory, `--restricted`, empty cwd (details in `daemon/ai-chat/README.md`). An old daemon lacks the route (404) → question goes unanswered.
- System prompt = `resources/contact-persona.md` only; PERSONA.md, MEMORY.md and `system_message` are excluded.
- `wrapContactQuestion()`: text starts with `Pertanyaan dari kontak (penanda …)` so it never begins with `/`; every `@` not preceded by a letter/digit becomes `＠` (the CLI reads `@file` even without tools); content is wrapped in `<<<{marker}` … `{marker}>>>` with a random 12-hex marker per message.
- Asker = the frame `sender` (verified by the P2P daemon) and must be in `P2pService::listContacts()`; a differing payload `from` or unknown sender → query dropped without reply. For DChat proxy, the author from key `msg:{author}:{ts}` must be a known contact. Session id: `p2p-contact:{sha256(sender)[0:24]}` or `p2p-delegate:{topic}`.
- Guards (`guardConfig()`; defaults from `config('ai-chat.contact_*')` when set, else the numbers below):

| Guard | Default | Notes |
|---|---|---|
| `contact_rate_per_minute` | 6 | per session id; clamped to min 1, so owner's `rate_per_minute=0` has no effect |
| `contact_global_rate_per_minute` | 30 | whole contact path; clamped to min 1 |
| `contact_daily_cost_cap` | 1.0 USD | own daily cache key `ai-chat:contact-cost:{date}`; contact cost never counts toward owner's cap; value ≤ 0 closes the contact path |
| question length | 4000 chars | maximum |

- Guard refusals (`Exceptions/ContactAnswerRefused`) are relayed to the contact without logging; AI disabled / daemon unreachable / daemon error → `Log::warning`; other errors → `report()`. For the last two, a `dagent/query` asker only receives "Asisten tak bisa menjawab saat ini."; DChat proxy stays silent.
- Contact turns are not written to `ai_chat_messages`; `recall` drops `p2p-*` sessions, and route `api/ai-chat/{session}/message` rejects `p2p-*` ids (422).

## Agent-mesh answers for peers

The widget binds core's `IsolatedAnswerer` (`Services/AgentAnswerer`) and `ContactBudget` (`Services/AgentContactBudget`). A `model: true` capability answers a peer through core `ModelAnswers::answer()`, which reaches `AiChatService::answerAgent()`:

- Session id `p2p-agent:` + the core session key (one per sender, project, and thread or capability), so the `p2p-*` exclusions above apply (not recalled, not reachable from `api/ai-chat/{session}/message`).
- Route `isolated-messages` with the contact persona plus the capability scope, the question wrapped by `wrapContactQuestion()`, and, when the capability has scoped tools, `scoped_mcp` pointing at core's `/mcp/agent` with a per-session token. Nothing else (no `dlabs` MCP, memory, or tools).
- Cost goes to the contact daily cap, also for failed turns (the daemon reports `cost_usd` on `422`). Before each turn one turn's maximum (`services.aichatd.isolated_max_budget_usd`) is reserved under a cache lock as its own entry that expires after the AI timeout plus 2 minutes, and released best effort after the turn (a failed release is reported, never rethrown, so a paid answer is not requeued; the entry then ages out). `AICHATD_ISOLATED_MAX_BUDGET_USD` must have the same value for Laravel and for aichatd, which reads it as `--max-budget-usd`: a smaller Laravel value under-reserves; `AgentContactBudget::exhausted()` is true when spent + reserved + one turn would pass the cap (≤ 0 closes it), and a reservation that would pass it throws `AnswerFailed` with `budget`. For `p2p-agent:` sessions core's `MeshRateLimits` replace the `guardContact()` rate limits.
- Daemon unreachable, `404`/`405` (old daemon), or `503` (no CLI) → `AnswererUnavailable`, so core keeps the request queued (bounded by core's wait caps). A per-turn budget overrun (`budget_exceeded`) → `AnswerFailed`, final. `409`, `500`, other `422`, or AI disabled → a plain failure, which core retries up to its failed-attempt limit and then answers `unavailable`.
- The answer text is capped at `AiChatService::AGENT_ANSWER_MAX` (8000 characters) before it goes to the peer.

## Owner assistant on the agent mesh

The owner session gets these `dlabs` MCP tools (`Mcp/Tools/Agent/`) while `agent_mesh.enabled` is on, and the legacy `ask_peer_agent` while it is off; both decide per MCP request (`shouldRegister`), so a long-lived worker follows the flag:

| Tool | Does |
|---|---|
| `agent_list` | local capabilities, and per shared project its members with the capabilities of their last `agent.card` |
| `agent_invoke` | local capability as owner; a `read` runs, an `action` is only proposed |
| `agent_ask_peer` | `agent.ask` to a member resolved by name through the core roster (`membersOf`); never guesses, sends nothing without a matching card; returns `pending` + `corr_id` at once. Presence (`core.presence`) and availability (`dcalendar.availability`) are reached only this way |
| `agent_request_action` | proposes a peer action |
| `agent_results` | status and answers by `corr_id` or `confirmation_id` |
| `agent_thread` | open (skips participants without that agent's card, reported `unavailable`), ask a turn, read, stop |

People resolve through the roster: an exact name (case-insensitive) first, else a single partial match, else the candidates are listed back; an endpoint id resolves for a member, and for the project creator even when the roster does not list them. Projects resolve the same way by uid or title. Every text that came from a peer (answers, data, artifacts, thread turns, thread topics) is returned wrapped by core `UntrustedText::wrap()` between random markers; peer-written names and titles in listings and messages go through `UntrustedText::line()` (one line, no control characters or marker look-alikes, capped). `agent_thread` asks only members that are participants of the thread.

Asking after peer data (`docs/10-planning/40-agent-mesh.md` §3.8): `Services/AgentTurnTaint` binds core `Contracts\TurnTaint` and marks the assistant session (`ai_chat_sessions.peer_data_at`) for good once a tool hands it peer-written content: a peer answer from `agent_results` or the legacy `ask_peer_agent`, `agent_thread read` with peer turns or a peer-opened thread, `agent_invoke` or a confirmation result of a `peerContent` capability, `recall` hits from a marked chat, `get_desktop_context` with a content-set plugin window title, and core `p2p.list_peer_agents` / `task.list` with peer tasks. In a marked session `agent_ask_peer`, `agent_thread ask|open`, and `agent_invoke` of a read with arguments return `needs_owner_confirmation` (kinds `read_question`, `thread_ask`, `thread_open`; approve sends exactly the stored question, arguments, topic, and participants), `ask_peer_agent` refuses, and core `p2p.connect_via_pairing_code` and `task.delegate` refuse. File writes are closed in three layers. Inside the turn that first brings member data in, `sendMessage()` passes `peer_state_url` (`AiChatService::peerStateUrl()`, the loopback host and port of `/mcp/dlabs` plus `/api/ai-chat/{session}/state`) and aichatd's PreToolUse hook on Write/Edit/MultiEdit/NotebookEdit asks it before every write and denies once `peer_data` is set or the call fails. Later turns run with `tools: ["Read"]` (`AiChatService::PEER_DATA_TOOLS`; also whenever no loopback state URL can be built). And `Services/PeerReview` snapshots MEMORY.md and PERSONA.md before a clean turn; if the turn ended with the chat marked and either changed, the pre-turn content is restored (temp file + rename) and the attempt is kept under its own timestamped id in `storage/app/ai-chat/peer-review/` (outside the assistant workspace, never overwritten), listed by `GET api/ai-chat/peer-review` and shown in the open panel to keep (`POST …/{id}/accept`) or discard (`…/discard`). A restore also undoes what a concurrent chat wrote to the same file during that turn; that edit is then in review too. The PreToolUse deny was checked against the installed Claude Code CLI (honoured under `bypassPermissions`).

Replies render through their own `Marked` instance with `safeRenderer(mod, { remoteImages: false })`: an image on another host becomes a link, so showing a reply never makes a request a peer could have chosen. A new chat starts clean; there is no reset, since clearing the mark would not remove the text from the model's context. The session is the `X-AiChat-Session` header the owner session's `dlabs` MCP server carries (set by `buildMcpServers`, not by the model); an unknown or `p2p-*` session counts as marked. A call without the header is not an assistant chat (`TurnTaint::tracked()` false): it keeps every tool, but sends toward peers still count as marked and confirm or refuse (so the owner's own client, e.g. Claude Code on `/mcp/dlabs`, cannot delegate tasks or workflow steps to peers over MCP; that is done from the desktop task list); only tracked marked chats get the reduced tool set, peer-provenance stamps, and the desktop refusal (`Defaults::trackedTaint()`). `sendMessage()` returns `peer_data`, and `GET api/ai-chat/{session}/state` answers it on session load, so the panel's note under the conversation (sends to members are confirmed, memory and files can no longer be edited) also shows right after a reload. Tasks written through the shared board are stamped `metadata.p2p_shared_board` by `POST api/tasks/sync-remote` and mark the chat when `task.list` returns them.

`mcp_endpoints` (extra MCP servers in settings) join every owner turn with the whole conversation; entries pointing at this node's own `/mcp/*` (loopback or the app host) are dropped by `AiConfigService::normalizeMcpEndpoints()`, since they would reach `dlabs` without the session header and so without tracking. Their tools can send anything anywhere and their results are not marked, so add only servers you trust as much as this computer.

## Agents window

Window surface `ai-chat-agents` (`frontend/agents/`), opened from the panel's **Agents** button, which shows only while the confirmations route answers (mesh on) and counts what waits for the owner; new items raise a toast with an Open action (`pendingWatch.js`, every 30 s while visible). Tabs:

- **Approvals**: assistant proposals (`api/ai-chat/agent/confirmations`) and peer action requests (`GET api/agent-mesh/queue`), each with sender, project, capability, thread, and the full arguments (`CodeBlock`), Approve / Reject.
- **My requests**: what this node asked peers (`GET api/agent-mesh/requests`) with status and reason; `pending_approval` says the member must approve it on their computer.
- **Threads**: live / waiting / closed with turns against the cap, participants, close reason, every turn, and Stop through the kernel confirm.
- **Audit log**: `GET api/agent-mesh/audit` in a sortable `DataGrid`, filtered by member, capability, decision, and text; a row menu sets the contact's `deny` override.
- **Repositories**: per shared project the roster's repo hint, the confirmed folder or a suggestion, Confirm / Remove (`api/agent-mesh/repo-bindings`).

The toolbar shows the node's presence (`GET api/agent-mesh/presence`) with a link to DCalendar, which owns the presence switch. Peer text is shown through `PeerText.svelte` as plain text marked as data. The views poll every 10 s while the window is visible. Core agent-mesh URLs are platform endpoints, so they are not under `ctx.apiBase`.

## History search (`recall`)

`recall` uses LIKE, not FTS5 (at hundreds of messages LIKE is instant; FTS5 adds a virtual table, sync triggers, and a `widget:uninstall --purge` path). Quality rules:

- query split per token; **all** tokens must appear in the same message (a single LIKE over the whole query makes two distant words unfindable)
- ranking: token coverage dominates; recency is only a bonus ≤2 points so it does not degenerate into `latest()`
- snippet taken around the match (not the first 500 chars)
- each result carries one neighboring message; max 2 results per session; one conversation cannot take two slots
- if no message contains all tokens, falls back to loose matching **and says so** in the answer text

Logic: `widgets/AiChat/Support/RecallQuery.php` (pure, no DB), guarded by `widgets/AiChat/Tests/Feature/RecallToolTest.php`. **Revisit FTS5 if** `ai_chat_messages` exceeds ~50k rows or recall becomes noticeably slow, not because of the FTS5 label.

See also: [`daemon/ai-chat/README.md`](daemon/ai-chat/README.md), [`docs/00-reference/40-feature-map.md`](../../docs/00-reference/40-feature-map.md).
