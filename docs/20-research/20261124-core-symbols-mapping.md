# Research & Audit: Core Symbols Mapping to WIT v1 (P3.1)

Snapshot: 2026-11-24.
Task: P3.1 Extension points and WIT v1.
Inventory: Scanned all PHP `use` declarations in `plugins/` and `widgets/` matching core contracts, registries, services, licensing, agent mesh, events, commerce, support, and MCP.

## 1. Full Core Symbol Mapping Table

| Category | PHP Core Symbol | Used By | WIT Capability / Interface | Phase Milestone |
|---|---|---|---|---|
| **AgentMesh** | `App\AgentMesh\AgentMeshServiceProvider` | DCalendar, AiChat | `extensions.call("agent", ...)` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Answering\UntrustedText` | AiChat | `extensions.call("agent", "untrusted-text")` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Contracts\AvailabilitySource` | DCalendar | `extensions.call("schedule-source", ...)` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Contracts\ContactBudget` | AiChat | `p2p` / `core.contact-budget` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Contracts\IsolatedAnswerer` | AiChat | `extensions.call("assistant-scope", ...)` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Contracts\TurnTaint` | AiChat | `permission.write_guard` | P3.3 / P3.5 |
| **AgentMesh** | `App\AgentMesh\Events\AgentResultReceived` | AiChat | `events.on-event("agent.result", ...)` | P3.4 |
| **AgentMesh** | `App\AgentMesh\Inbound\ApprovalQueue` | DCalendar | `core.task-info` / `core.update-task` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Inbound\ResultFields` | AiChat | `extensions.call("agent", ...)` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Mesh\AgentMeshClient` | AiChat | `p2p.mailbox-send` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Mesh\PeerCards` | AiChat | `p2p` / `core` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Models\AgentAuditEntry` | AiChat | `log.log` / `db.execute` | P3.3 |
| **AgentMesh** | `App\AgentMesh\Models\AgentInbound` | DCalendar | `p2p` mailbox inbound / `bus` | P3.4 / P3.5 |
| **AgentMesh** | `App\AgentMesh\Models\AgentOutbound` | AiChat | `p2p.mailbox-send` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Models\AgentRoster` | DCalendar, AiChat | `core` agent roster | P3.5 |
| **AgentMesh** | `App\AgentMesh\Models\AgentThread` | AiChat | `core` threads / `db` | P3.3 / P3.5 |
| **AgentMesh** | `App\AgentMesh\Policy\AgentPolicy` | AiChat | `permission` checks | P3.3 |
| **AgentMesh** | `App\AgentMesh\Policy\AnswerFailed` | AiChat | `extensions.call` error result | P3.5 |
| **AgentMesh** | `App\AgentMesh\Policy\AnswererUnavailable` | AiChat | `extensions.call` error result | P3.5 |
| **AgentMesh** | `App\AgentMesh\Policy\Defaults` | AiChat | `settings.get` | P3.3 |
| **AgentMesh** | `App\AgentMesh\Policy\PolicyGates` | DCalendar | `permission` checks | P3.3 |
| **AgentMesh** | `App\AgentMesh\Policy\PrivateProjects` | DCalendar | `core.get-projects` / filter | P3.5 |
| **AgentMesh** | `App\AgentMesh\Presence\PresenceService` | DCalendar | `p2p` presence / feed | P3.5 |
| **AgentMesh** | `App\AgentMesh\ProjectRef` | DCalendar, AiChat | `core.project-info` | P3.5 |
| **AgentMesh** | `App\AgentMesh\RefusalReason` | DCalendar, AiChat | `extensions.call` error string | P3.5 |
| **AgentMesh** | `App\AgentMesh\Registry\AgentCall` | DCalendar | `extensions.call("agent", ...)` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Registry\AgentCard` | DCalendar, AiChat | `extensions.call("agent", "card")` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Registry\AgentRegistry` | DCalendar, AiChat | `extensions.call("agent", ...)` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Registry\AgentResult` | DCalendar, AiChat | `extensions.call("agent", "result")` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Registry\Caller` | AiChat | `p2p.identity` / caller ID | P3.5 |
| **AgentMesh** | `App\AgentMesh\Registry\Capability` | DCalendar, AiChat | `extensions.call("agent", "capabilities")` | P3.5 |
| **AgentMesh** | `App\AgentMesh\Roster\ProjectRoster` | DCalendar, AiChat | `core` roster / `p2p` contacts | P3.5 |
| **AgentMesh** | `App\AgentMesh\Sweeper\AgentMeshSweeper` | DCalendar | `jobs.run-job("agent-mesh-sweep")` | P3.4 |
| **AgentMesh** | `App\AgentMesh\Threads\AgentThreads` | AiChat | `core` threads / `db` | P3.5 |
| **Commerce** | `App\Commerce\Order\BuyerReplyAddress` | DMarket | `core` commerce orders | P3.5 |
| **Commerce** | `App\Commerce\Order\Models\OrderRecord` | DMarket | `core` commerce orders / `db` | P3.3 / P3.5 |
| **Commerce** | `App\Commerce\Order\OrderMessenger` | DMarket | `p2p.mailbox-send` | P3.5 |
| **Commerce** | `App\Commerce\Order\OrderRecords` | DMarket | `core` commerce orders | P3.5 |
| **Commerce** | `App\Commerce\Order\OrderStatus` | DMarket | `core` commerce orders | P3.5 |
| **Commerce** | `App\Commerce\Order\OrderTopic` | DMarket | `p2p` feed / doc | P3.5 |
| **Commerce** | `App\Commerce\Order\OrderVertical` | DMarket | `core` commerce orders | P3.5 |
| **Commerce** | `App\Commerce\SigningKey` | DMarket | `secrets` / `licensing` | P3.3 / P3.5 |
| **Events** | `App\Events\AuthorityEventStored` | DMarket | `events.on-event("authority.stored")` | P3.4 |
| **Events** | `App\Events\CertRevoked` | DMarket | `events.on-event("cert.revoked")` | P3.4 |
| **Events** | `App\Events\OrderInboxChanged` | DMarket | `events.on-event("order.inbox")` | P3.4 |
| **Events** | `App\Events\P2pInboundEvent` | DCalendar, DChat, DMarket, AiChat | `events.on-event("p2p.inbound")` | P3.4 |
| **Events** | `App\Events\PluginChanged` | AiChat | `events.on-event("plugin.changed")` | P3.4 |
| **Licensing** | `App\Licensing\Canonical` | DMarket | `licensing.verify-signature` | P3.5 |
| **Licensing** | `App\Licensing\Capability` | DMarket | `licensing.get-status` | P3.5 |
| **Licensing** | `App\Licensing\Cert\OperationalSignerCert` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Cert\ReleaseSignerCert` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Cert\ResellerCert` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Cert\RootPolicy` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Cert\SignerEndpointBinding` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\DomainSeparation` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Governance\AuthorityEvent` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\License\Entitlement` | DMarket | `licensing.license-status` | P3.5 |
| **Licensing** | `App\Licensing\License\IssuerEvent` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\License\LicenseBundle` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\License\LicensePayload` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\License\PayloadVault` | DMarket | `secrets` / `licensing` | P3.3 / P3.5 |
| **Licensing** | `App\Licensing\Runtime\GateReadiness` | DMarket | `licensing.get-status` | P3.5 |
| **Licensing** | `App\Licensing\Runtime\LicenseFreshness` | DMarket | `licensing.get-status` | P3.5 |
| **Licensing** | `App\Licensing\Runtime\LicenseService` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Runtime\Trial\TrialRecord` | DMarket | `licensing.license-status` | P3.5 |
| **Licensing** | `App\Licensing\Runtime\Trial\TrialService` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\SignedStruct` | DMarket | `licensing.verify-signature` | P3.5 |
| **Licensing** | `App\Licensing\Store\AuthorityIngestPipeline` | DMarket | `licensing` host pipeline | P3.5 |
| **Licensing** | `App\Licensing\Store\CertResolver` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\EntitlementCacheUpdater`| DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\IngestOutcome` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\IngestResult` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\LicenseIngestPipeline` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\LicenseTopic` | DMarket | `p2p` feed / doc | P3.5 |
| **Licensing** | `App\Licensing\Store\Models\EntitlementCacheRecord` | DMarket | `licensing.license-status` | P3.5 |
| **Licensing** | `App\Licensing\Store\Models\StoredAuthorityEvent` | DMarket | `licensing` / `db` | P3.3 / P3.5 |
| **Licensing** | `App\Licensing\Store\Models\StoredIssuerEvent` | DMarket | `licensing` / `db` | P3.3 / P3.5 |
| **Licensing** | `App\Licensing\Store\RootPolicyResolver` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\StaticRootPolicyResolver` | DMarket | `licensing` | P3.5 |
| **Licensing** | `App\Licensing\Store\WireCodec` | DMarket | `licensing` serialization | P3.5 |
| **Licensing** | `App\Licensing\Verifier\ChainVerifier` | DMarket | `licensing.verify-signature` | P3.5 |
| **Mcp** | `App\Mcp\Attributes\AllowedWithPeerData` | AiChat | `mcp.tool-def.allowed-with-peer-data` | P3.2 / P3.5 |
| **Mcp** | `App\Mcp\Servers\DlabsServer` | AiChat | `dlabs-mcp` host routing | P3.5 |
| **Mcp** | `App\Mcp\Tools\*` (Desktop, P2P, System, Tasks) | AiChat | `mcp.list-tools` / `call-tool` | P3.5 |
| **Services** | `App\Services\AiConfigService` | AiChat, DCalendar | `settings.get` / `secrets` | P3.3 |
| **Services** | `App\Services\AiOneShotService` | Greeting | `packages.call("ai-chat", ...)` | P3.5 |
| **Services** | `App\Services\P2pAgentService` | AiChat | `p2p.mailbox-send` | P3.5 |
| **Services** | `App\Services\P2pService` | DCalendar, DChat, DMarket, AiChat | `p2p` host capability | P3.5 |
| **Support** | `App\Support\AichatdTransport` | AiChat | Replaced by `dlabs-agent` in-process | P2.6 / P3.5 |
| **Support** | `App\Support\ApiMessage` | DCalendar, DChat, DSystem | `dlabs-http::ApiMessage` / WASI HTTP | P3.2 |
| **Support** | `App\Support\AssistantScopeRegistry` | AiChat | `extensions.call("assistant-scope")` | P3.5 |
| **Support** | `App\Support\McpToggleStore` | DSystem | `kv` / `settings` | P3.3 |
| **Support** | `App\Support\McpToolRegistry` | DSystem, AiChat, Metrics | `mcp.list-tools` | P3.5 |
| **Support** | `App\Support\PinnedBlobRegistry` | DChat, DMarket | `extensions.call("pinned-blob")` | P3.5 |
| **Support** | `App\Support\PluginLifecycle` | DChat | `lifecycle` export | P3.2 |
| **Support** | `App\Support\PluginManager` | AiChat | `core` / `packages` | P3.5 |
| **Support** | `App\Support\PluginPackager` | DChat, DMarket, DSystem | Replaced by `cargo dlabs pack` | P3.6 / P3.8 |
| **Support** | `App\Support\ProtectedPackage` | DCalendar, DChat, DSystem | `settings.get("protected-packages")` | P3.3 |
| **Support** | `App\Support\Runner` | DChat | Replaced by `dlabs-supervisor` | P2.5 / P3.4 |
| **Support** | `App\Support\Updater\*` | DSystem | Host updater service | P3.8 |
| **Support** | `App\Support\WidgetLayout` / `WindowLayout` | AiChat | `realtime.publish` / `settings` | P3.3 / P3.4 |

## 2. Capabilities Coverage Plan

- **Batch 1 (P3.3):**
  - `db`: Package SQLite schema, queries, mutations, transactions
  - `kv`: Key-value cache with TTL
  - `settings`: Node and user global settings
  - `files`: Scoped directory access (`data`, `projects`, `home`)
  - `secrets`: At-rest encryption and decryption with node key
  - `i18n`: Message translation and localization catalogs
  - `log`: Structured logging tagged by package slug

- **Batch 2 (P3.4):**
  - `process`: Program execution allowlisting (`git`, `docker`, CLI binaries)
  - `http-client`: Host/port allowlisted outbound HTTP
  - `realtime`: Private and package-scoped broadcast channels
  - `bus`: Inter-component typed event bus, background job enqueueing, schedules

- **Batch 3 (P3.5):**
  - `p2p`: Mailbox send/receive, CRDT documents, content-addressed blobs, identity
  - `licensing`: Entitlement status, license checks, canonical struct verification
  - `core`: Projects, workspace tasks, agent mesh roster/threads, commerce orders
  - `packages`: Cross-package extension calls
  - `mcp`: Tool export registration and dispatching
