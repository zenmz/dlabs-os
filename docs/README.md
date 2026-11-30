# DLabsOS core docs

Platform only: desktop kernel, package system, P2P kernel, runner, license gate. Package domain docs live in
`plugins/{Name}/docs/`. Open work: `plugins/{Name}/docs/pending-work.yml`; core and built-in packages:
`.dlabs/handovers/pending-work.yml` (machine-local, untracked).

## Rules

- **Code is the source of truth.** If docs and code disagree, fix the doc in the same commit.
- **Current state, not history.** No phase tables, no "previously X, now Y". Real pitfalls are written as present limits.
- **One fact, one home.** Each decision is plain text (rule + reason) in the doc that owns its domain; rejected alternatives go in that doc's `## Rejected alternatives`. Package decisions live in the package README/`docs/`.
- **Platform docs never enumerate concrete plugins/widgets**: the catalog is `manifest.json` (enforced by `tests/Feature/DocsBoundaryTest.php`).
- **This file is the index**: add, move, or delete a doc → update its row here. Naming: [`00-naming-convention.md`](00-naming-convention.md).

## Index

### 00-reference — current state, matches the code

| Doc | Covers |
|---|---|
| [00-architecture](00-reference/00-architecture.md) | Components, request flow, layering, core contracts |
| [05-branding](00-reference/05-branding.md) | Product brand vs local hostname |
| [10-structure](00-reference/10-structure.md) | Repo layout, naming, `.gitignore` boundaries |
| [20-database](00-reference/20-database.md) | Internal SQLite schema, table ownership |
| [30-runtime-paths](00-reference/30-runtime-paths.md) | Files/artifacts read and written, launchd, Octane, `aichatd` transport |
| [35-process-runner](00-reference/35-process-runner.md) | `drunnerd`: discovery, supervision, manifest `daemon` contract, `ServiceManager` |
| [55-agent-providers](00-reference/55-agent-providers.md) | Agent CLIs behind AI Chat: capabilities, the Codex own-home rule, aichatd errors |
| [40-feature-map](00-reference/40-feature-map.md) | Route → controller → service → artifact per core feature |
| [70-docker-test-harness](00-reference/70-docker-test-harness.md) | Four-peer Docker harness and its traps |
| [72-container-image](00-reference/72-container-image.md) | Image build, prune, CI, runtime contents |
| [75-native-release](00-reference/75-native-release.md) | Native bundle: assemble, sign, verify, install |
| [80-updates](00-reference/80-updates.md) | Git-based node self-update |

### 00-reference/50-workspace — Svelte desktop, packages, P2P ([index](00-reference/50-workspace/README.md))

| Doc | Covers |
|---|---|
| [00-desktop-kernel](00-reference/50-workspace/00-desktop-kernel.md) | Window manager, theme, `ctx.ui`, card registry, boot payload |
| [01-dock-launchpad-icons](00-reference/50-workspace/01-dock-launchpad-icons.md) | Dock, desktop icons, Launchpad |
| [10-plugins](00-reference/50-workspace/10-plugins.md) | Plugin manifest, loader, lifecycle, `protected`/`headless`, packaging |
| [20-widgets](00-reference/50-workspace/20-widgets.md) | Widget surfaces, fluid grid layout |
| [21-package-daemons](00-reference/50-workspace/21-package-daemons.md) | Manifest `daemon`/`daemons`, `daemon:sync` |
| [30-design-system](00-reference/50-workspace/30-design-system.md) | `@dlabsos/ui` rules, tokens, CSS architecture |
| [31-ui-components](00-reference/50-workspace/31-ui-components.md) | Component props and behavior |
| [32-code-editor](00-reference/50-workspace/32-code-editor.md) | `CodeEditor` contract |
| [33-diagram](00-reference/50-workspace/33-diagram.md) | Mermaid/DBML rendering |
| [40-skins](00-reference/50-workspace/40-skins.md) | Runtime CSS skins |
| [50-mcp-tools](00-reference/50-workspace/50-mcp-tools.md) | Laravel MCP server, package tools |
| [60-lock-onboarding](00-reference/50-workspace/60-lock-onboarding.md) | Welcome wizard, PIN lock |
| [80-svelte-legacy-reactivity](00-reference/50-workspace/80-svelte-legacy-reactivity.md) | Runes stores in legacy-mode components |
| [90-i18n](00-reference/50-workspace/90-i18n.md) | `@dlabsos/i18n`, catalogs, language policy |

### 00-reference/50-workspace/70-p2p — P2P kernel `p2pd` ([index](00-reference/50-workspace/70-p2p/README.md))

| Doc | Covers |
|---|---|
| [00-concepts-topology](00-reference/50-workspace/70-p2p/00-concepts-topology.md) | Peers, dial-by-key, CRDT convergence, topics |
| [10-transport-api](00-reference/50-workspace/70-p2p/10-transport-api.md) | HTTP routes, stability contract |
| [11-blob-custody](00-reference/50-workspace/70-p2p/11-blob-custody.md) | Blob transfer, custody, `incoming/` quota/TTL |
| [12-stream-tunnel](00-reference/50-workspace/70-p2p/12-stream-tunnel.md) | `stream` byte tunnel |
| [20-contacts-directory](00-reference/50-workspace/70-p2p/20-contacts-directory.md) | `ContactStore`, contact sync |
| [21-liveness-ghost-pruning](00-reference/50-workspace/70-p2p/21-liveness-ghost-pruning.md) | Dead-peer hiding |
| [22-presence-discovery](00-reference/50-workspace/70-p2p/22-presence-discovery.md) | mDNS, presence cache, bootstrap |
| [25-relay-store-forward](00-reference/50-workspace/70-p2p/25-relay-store-forward.md) | Mailbox relay, keys, quotas |
| [30-doc-fabric](00-reference/50-workspace/70-p2p/30-doc-fabric.md) | `doc()` pipe |
| [40-mailbox](00-reference/50-workspace/70-p2p/40-mailbox.md) | `mailbox()` pipe |
| [50-feed](00-reference/50-workspace/70-p2p/50-feed.md) | `feed()` pipe |
| [60-trust-resilience](00-reference/50-workspace/70-p2p/60-trust-resilience.md) | Kernel guarantees, NAT/relay |
| [70-agent-mesh](00-reference/50-workspace/70-p2p/70-agent-mesh.md) | Agent mesh core contracts: roster, cards, requests, policy, threads, task inbox |
| [80-sentinel](00-reference/50-workspace/70-p2p/80-sentinel.md) | Oversized payload propagation |

### 00-reference/60-licensing — license engine `app/Licensing/` ([index](00-reference/60-licensing/README.md))

| Doc | Covers |
|---|---|
| [10-trust-chain](00-reference/60-licensing/10-trust-chain.md) | Root council, certs, capabilities |
| [11-key-protection](00-reference/60-licensing/11-key-protection.md) | Key envelopes, passphrase, root ceremony |
| [12-threat-model](00-reference/60-licensing/12-threat-model.md) | Threats, fail-closed/open, non-goals |
| [20-license-chain](00-reference/60-licensing/20-license-chain.md) | Per-issuer forest, payload, events |
| [21-replication-and-verification](00-reference/60-licensing/21-replication-and-verification.md) | Replication, forks, verification |
| [22-reseller-delegation](00-reference/60-licensing/22-reseller-delegation.md) | Reseller scope, quota, cascade revoke |
| [23-license-lifecycle](00-reference/60-licensing/23-license-lifecycle.md) | Issue, renew, revoke, migrate |
| [30-delivery-and-runtime](00-reference/60-licensing/30-delivery-and-runtime.md) | Package release, delivery, install |
| [31-runtime-enforcement](00-reference/60-licensing/31-runtime-enforcement.md) | `ctx.license`, gating, trial, clock |
| [40-invariants](00-reference/60-licensing/40-invariants.md) | Hard rules |
| [50-end-to-end-flow](00-reference/60-licensing/50-end-to-end-flow.md) | Purchase flow, ceremony orchestration, KeyVault |

### 10-planning, 20-research, 30-sessions

| Doc | Covers |
|---|---|
| [10-planning/20-backlog](10-planning/20-backlog.md) | Long-term direction |
| [10-planning/25-next-phase-plan](10-planning/25-next-phase-plan.md) | Remaining platform work, roadmap |
| [10-planning/30-p2p-mesh-fabric](10-planning/30-p2p-mesh-fabric.md) | P2P north star and kernel rules |
| [10-planning/35-whatsapp-extraction-and-viewer-plan](10-planning/35-whatsapp-extraction-and-viewer-plan.md) | WhatsApp backup extraction plan |
| [10-planning/40-agent-mesh](10-planning/40-agent-mesh.md) | Package agents, personal assistant, cross-peer tasks |
| [10-planning/50-rust-desktop](10-planning/50-rust-desktop/README.md) | Rust desktop rewrite: target architecture, plugin runtime, migration, executable workplan |
| [10-planning/60-dmarket-single-store-key-and-pin](10-planning/60-dmarket-single-store-key-and-pin.md) | One signing key per node and its PIN: the DMarket key model |
| [20-research/20261117-go-iroh-interop](20-research/20261117-go-iroh-interop.md) | Rewriting p2pd in Go (deferred) |
| [20-research/20261118-setup-localhost-windows](20-research/20261118-setup-localhost-windows.md) | Core on Windows localhost |
| [20-research/20261119-daemon-build-path-with-spaces](20-research/20261119-daemon-build-path-with-spaces.md) | Daemon build with spaces in path |
| [20-research/20261119-p2p-agent-and-dchat-communication](20-research/20261119-p2p-agent-and-dchat-communication.md) | Agent/human P2P communication, DChat |
| [20-research/20261119-p2p-outbox-windows](20-research/20261119-p2p-outbox-windows.md) | Mailbox outbox file names on Windows |
| [20-research/20261126-parity-e2e](20-research/20261126-parity-e2e.md) | Upstream parity E2E & test snapshot |
| [30-sessions/10-session-context](30-sessions/10-session-context.md) | This machine: `.env`, Supervisor logs, recovery |
