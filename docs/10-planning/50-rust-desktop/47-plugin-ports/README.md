# Workplan: port the remaining plugin repos to Rust (P0-P2)

Port every DLabsOS plugin repo that still runs on Laravel to a Rust WASM guest, from its newest upstream commit. Read this file first, then the area file of the task you take. Task fields and the definition of done follow [46-upstream-sync](../46-upstream-sync/README.md#rules-for-the-executing-agent); the per-module recipe is [50-porting-playbook](../50-porting-playbook.md).

## Scope

| Group | Repos (`git.dlabs.id/dlabs-os/*`) | Area file |
|---|---|---|
| Independent | DTabula, DChitChat, DKit (done) | [10-independent](10-independent.md) |
| DMarket family | DLicenseOrg, DMarketIssuance, DMarketGovernance, DMarketOps, DMarketCatalog, DMarketOrderApproval, DMarketReleasePublishing, DMarketReseller, DMarketResellerAdmin, DMarketGoods | [20-dmarket-family](20-dmarket-family.md) |

Already Rust, kept current by the upstream-sync workplan: DCode (S5), DSpec (S6), DProject (S7), DVault (S9), DNote, DCodeServer, DContainer, DWebEnv (no new upstream commits).

Not ported (owner decision): **DNetAdmin**, **DSSH**, **DataTracert**, **DAndroid** (dropped from the plan; their GitHub repos are to be deleted), **DMigrasi** (82k lines of Go daemon), **DWallet** and **DWalletIssuance** (they need `App\Wallet`, which upstream core deleted in `797c1ce`), and the old **DChat** repo (superseded by the built-in `plugins/DChat`). The non-plugin repos `core`, `docs`, `android-shell` and `dlabs-sync-server` are out of scope.

## Packaging rule: ported plugins are never bundled

The desktop installer ships only the built-in set: `crates/xtask/src/desktop_bundle.rs::builtin_packages` copies a package only when its manifest says `"protected": true`, and in CI only the five core plugins (DCalendar, DChat, DMarket, DNotify, DSystem) and five widgets exist because `.gitignore` excludes every other `plugins/*`. Therefore, for every port:

- the manifest keeps `"protected": false` (or omits it);
- the plugin is never added to the `!/plugins/<Name>` whitelist in core `.gitignore` and never committed to core;
- it is installed at runtime (DSystem install, DMarket, or `dlabs-server package install <file.dlpkg>`).

## Repository layout per port

| Item | Value |
|---|---|
| Working checkout | `plugins/<Name>` in the core tree (gitignored), cloned from `origin` = `https://git.dlabs.id/dlabs-os/<Name>.git` |
| Push target | remote `github` = `https://github.com/zenmz/<Name>.git`, private, created with `gh repo create zenmz/<Name> --private`; never push to `origin` |
| Branch | `dev`, mirrored to `main` (`git push github dev dev:main`), as in DNote and DContainer |
| Read-only upstream copy | `../plugin-upstream/<Name>` (shallow clone at the head listed per task) |

## Shape of a finished port

Match the already-ported packages (`plugins/DNote`, `plugins/DContainer`):

- `Cargo.toml` (own `[workspace]`, crate types `cdylib` + `rlib`, `dlabs-plugin-sdk = { path = "../../crates/dlabs-plugin-sdk" }`), `src/lib.rs` building a `Package` with `.router(..)`, `.event(..)`, `.job(..)`, `.extension(..)` and `.mcp_tool*(..)`;
- `server/migrations/0001_baseline.sql` folding every upstream `database/migrations/*.php` into SQLite DDL; later changes are new files;
- `server/backend.wasm` built with `CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path plugins/<Name>/Cargo.toml`;
- `frontend/` unchanged from upstream except imports that moved in the kernel (`@dlabsos/ui`, `@dlabsos/shared`); bundle with `node scripts/build-package-frontend.mjs plugins/<Name>`;
- `manifest.json` with `"backend": "<Name>"`, the host `permissions` the guest really needs, and no `daemon` block that runs PHP;
- the Laravel sources (`*.php`, `routes.php`, `database/`, `Tests/` PHP) removed in a final commit, as DNote did (`a938c1f`).

## Mapping rules specific to plugins

| Upstream | Rust |
|---|---|
| `routes.php` group `api/plugins/<slug>` | `Router` in the guest; same paths, methods, status codes, `ApiMessage` keys |
| `Console/Commands/*` (artisan) | guest jobs (`.job(...)`) or extensions (`.extension(...)`), triggered by routes or the core job queue; a scheduled command needs the missing manifest schedule (gap in [46 README](../46-upstream-sync/README.md#pre-existing-gaps-that-block-tasks)) |
| `Mcp/Tools/*` | guest MCP tools (`.mcp_tool_with_schema(..)`) with the same names and input schemas |
| Listeners on `P2pInboundEvent` | `p2p.inbound` event handler; declare mailboxes/feeds/`signal` in `permissions.p2p` |
| `use App\Plugins\<Other>\...` | no shared code between guests: call the other package through `packages.call-package` extensions it exposes, or fold the needed pure logic into the caller |
| Go daemon `daemon/<slug>` | Rust sidecar `daemon/<slug>` (crate, `runtime: "rust"`, built by cargo, supervised by `crates/dlabs-supervisor`), only when the work cannot run in WASM (raw sockets, ICMP, PTY); otherwise inline it in the guest |
| PHP daemon (`artisan ...` in `daemon`/`daemons`) | a guest job, or a Rust sidecar when it must stay resident |

## Order

| Order | Tasks | Why |
|---|---|---|
| 1 | P0.1 | Repos and checkouts for every port |
| 2 | P1.1 DTabula, P1.2 DChitChat, P1.3 DKit | Done |
| 5 | P2.x | After DMarket core S4.1-S4.11 in [46-upstream-sync/40-dmarket](../46-upstream-sync/40-dmarket.md) |

## Upstream freshness (measured per commit, not by count)

A repo can be "behind" while its content is already ported: DVault's three-pane layout was cherry-picked, so its commit
still counts as missing. The check that matters is whether a commit's diff reverse-applies to the ported tree
(`git -C plugins/X diff C^ C | git -C plugins/X apply -R --check`).

| Repo | Up to date | Still missing |
|---|---|---|
| DNote, DContainer, DCodeServer, DWebEnv, DKit, DChitChat, DTabula | all | — |
| DVault | yes | the two storefront commits (`c854221`, `5395743`), blocked on the DMarket storefront consumer |
| DProject | no | AI Chat overlay (`95a33fb`, needs S7.1 MCP), storefront pair |
| DSpec | no | 11 commits, S6 (backend is a stub; `33ef28c` is a PHP test that must be rewritten as JS) |
| DCode | no | 19 commits, S5 (needs S5.3 terminal, S5.5 `/ai/run`, S5.7 AI panel first) |

## Execution order for the remaining upstream commits

Every remaining commit waits on a build block; the blocks themselves are ordered. Land them in this sequence and each
phase ends with something runnable.

| Phase | Block | Why it comes here | Unblocks |
|---|---|---|---|
| 0 | **Transport decision (blocks phase 1).** Upstream `AiPanel.svelte` streams over `ws://{termd.host}:{termd.port}/agent?token=` with termd's own framing, after `POST /ai/run` answers `{engine, model, lead?, task_ids?}`. The core agent runtime speaks HTTP instead: `/v1/sessions/{id}/turns` (poll `/v1/turns/{id}`) and `/v1/sessions/{id}/stream` (SSE). One of the two must give: either a termd-compatible WebSocket facade over `dlabs-agent`, or the panel ported onto the core's HTTP/SSE contract. **Decided (owner): the panel follows the core's HTTP/SSE contract.** `AiPanel.svelte` is ported onto `/v1/sessions/{id}/stream`, and the browser talks to the agent server directly (its CORS list already allows the core origin, as `DCodeServer` does with code-server); the guest keeps `/ai` (config read/write), `/ai/models` and `/ai/run`, which only starts a turn and answers `{engine, model, turn_id}`. The upstream panel stops being byte-identical — one protocol in core is worth more. |
| 1 | **S5.3, revised**: the agent runtime already exists in `crates/dlabs-agent` (Claude CLI, Anthropic API, Antigravity and Codex drivers, sessions, streaming, permissions, turn registry, its own HTTP API `/v1/models`, `/v1/sessions/{id}/turns`, `/v1/turns/{id}`). `start_agent_server` has **no caller**: nothing mounts it. The work is to mount it on the core router (or in-process) behind the DCode path the frontend speaks, not to port termd. | Nothing in DCode can run a model without a transport | `4e15124`, S5.5, S5.7 |
| 2 | **S5.5** DCode `/ai/run` + engines/models/run-config routes | The panel and the tasks planner both call it | `2107a76`, S5.7, S5.13 |
| 3 | **S5.7** AI panel, settings dialog, editor zoom, bottom terminal | Frontend for phases 1-2 | `5cb1f87`, `e304093`, `fb52b10`, part of `2107a76` |
| 4 | **S5.4 + S5.12** orchestrator (lead/workers, round accounting) | Needs phase 1 as its engine | `a50f7eb`, `9c98443`, `d953679` |
| 5 | **S5.6** skills catalogue, `/` menu, preamble | Needs phase 2 | `fa3d5ec` |
| 6 | **S5.9** developer workflow (quick open, search, CRUD, stash, task review) | Needs phase 3 | `a28c8a6`, `9c3221c` |
| 7 | **S5.10 + S5.11** Git page, zoom in the status bar | Needs phase 6 | `fb50088`, `fb52b10` |
| 8 | **S5.13** Tasks redesign, chat history, who answered | Needs phases 2, 3, 4 | `0755088` |
| 9 | **S6** DSpec backend: generators, audits, members, tags, drift, sync, mesh follow-ups | The largest block after DMarket; 11 commits land on it | `8388501` … `2c7b48c` |
| 10 | **S7.1** DProject MCP writes (real `dproject_write`, trusted project id) | The AI Chat overlay needs the tools to be real | `95a33fb` |
| 11 | **S4.1/S4.2 + S5.8** storefront: manifest `storefront`, `public/` in the packer, a host route for package images | One change makes every package's banner usable | the storefront pair in DCode, DProject, DSpec, DVault |

### Phase 2 detail (DCode AI panel, owner chose the HTTP/SSE contract)

`AiPanel.svelte` is 1 134 lines and its transport is one block: it posts `/ai/run`, then opens termd's WebSocket and
feeds every frame to `onEvent(engine, evt)`. On the core contract the work is:

1. **`frontend/lib/agentStream.js`** (new): `start({base, session, prompt, model, engine, cwd, onEvent})` → opens
   `EventSource(\`${base}/v1/sessions/${session}/stream\`)` with the prompt as query/params, and maps the core events
   (`delta`, `tool`, `usage`, `done`, `error` — see `crates/dlabs-agent/src/types.rs::AgentEvent`) onto the shapes
   `onEvent` already handles, so the panel keeps its renderer.
2. **`AiPanel.svelte`**: replace the `new WebSocket(...)` block with `agentStream.start(...)`, keep `run.engine`/
   `run.model` for the "who answered" line, and drop `bin`/`env`/`token` (the core spawns the CLI itself).
3. **Guest routes**: `/ai` (config: engine list, chosen engine/model, orchestrator lead+workers), `/ai/models`
   (proxy `/v1/models?provider=`), `/ai/run` (map to `POST {base}/v1/sessions/{id}/turns` with `turn_id`, `provider`,
   `cwd`, `mcp_servers`, and answer `{engine, model, turn_id}`). `core.agent-base-url` already returns the base.
4. **`AiSettingsDialog.svelte`** (401 lines): apply upstream as-is; it only touches `/ai` and `/ai/models`.

Verify: one turn against the live runtime (`crates/dlabs-agent` on `ports.ai_chat`), then the panel shows the reply and
the "answered by engine · model" line.

## Package health (measured, not assumed)

`cargo check` and `cargo test` per ported package: all of them are clean. DVault's 17 compile errors were repaired —
the host now exposes `core.machine-id` (`MachineIdResolver`, so the envelope binds to this machine), `vault.rs` gained the
`MasterVault` wrappers `routes.rs` was written against and lost the duplicated `match`, `session.rs` gained
`SessionStore`/`SESSION_HEADER`, `store.rs` moved to the package KV (core settings are read-only from a guest), and
`lib.rs` registers `store`. Tests: 2 unit + 7 crypto parity; clippy clean; the wasm loads and `/status` answers.

## P0 - Setup

### P0.1 Create the GitHub repos and the working checkouts
- **Status:** todo, blocked on GitHub. All 17 checkouts exist on branch `dev` with `origin` and `github` remotes. 10 GitHub repos exist: DTabula, DChitChat, DKit, DNetAdmin, DSSH, DataTracert, DAndroid, DLicenseOrg, DMarketIssuance, DMarketGovernance (DKit and DChitChat already pushed, `dev` + `main`). Two retry rounds still hit "You have created too many repositories, too quickly". GitHub's creation rate limit refused the last 7 (DMarketOps, DMarketCatalog, DMarketOrderApproval, DMarketReleasePublishing, DMarketReseller, DMarketResellerAdmin, DMarketGoods).
- **Remaining:** `gh repo create zenmz/<Name> --private` for DMarketOps, DMarketCatalog, DMarketOrderApproval, DMarketReleasePublishing, DMarketReseller, DMarketResellerAdmin, DMarketGoods once the limit resets (they all belong to the P2 group, which waits on S4.11 anyway).
- **Deleted:** `zenmz/{DNetAdmin,DSSH,DataTracert,DAndroid}` no longer exist (owner), and their local checkouts are gone.
- **Trap:** never install a port through `POST /api/packages/install` on a dev profile whose install root is this checkout: the installer replaces `plugins/<Name>` and deletes its `.git`. To see a port in the dev app, start it with `DLABS_ENABLE_PACKAGES=<slug>` instead.
- **Change:** for each repo in Scope: `gh repo create zenmz/<Name> --private`; `git clone https://git.dlabs.id/dlabs-os/<Name>.git plugins/<Name>`; `git -C plugins/<Name> remote add github https://github.com/zenmz/<Name>.git`; `git -C plugins/<Name> switch -c dev`.
- **Verify:** `git -C plugins/<Name> remote -v` lists `origin` and `github`; `git -C . status --short plugins/` is empty (core ignores them); `jq .protected plugins/<Name>/manifest.json` is `false` or `null`.
