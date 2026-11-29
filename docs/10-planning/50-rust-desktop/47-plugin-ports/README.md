# Workplan: port the remaining plugin repos to Rust (P0-P2)

Port every DLabsOS plugin repo that still runs on Laravel to a Rust WASM guest, from its newest upstream commit. Read this file first, then the area file of the task you take. Task fields and the definition of done follow [46-upstream-sync](../46-upstream-sync/README.md#rules-for-the-executing-agent); the per-module recipe is [50-porting-playbook](../50-porting-playbook.md).

## Scope

| Group | Repos (`git.dlabs.id/dlabs-os/*`) | Area file |
|---|---|---|
| Independent | DTabula, DChitChat, DKit (done) | [10-independent](10-independent.md) |
| DMarket family | DMarketGovernance, DMarketOps, DLicenseOrg, DMarketGoods; DMarketIssuance, DMarketCatalog, DMarketOrderApproval, DMarketReleasePublishing, DMarketReseller and DMarketResellerAdmin are folded into DMarket or removed | [20-dmarket-family](20-dmarket-family.md) |
| Sequence to zero PHP | waves W0-W6, gates, exit check | [30-php-exit-roadmap](30-php-exit-roadmap.md) |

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

- **DCode's AI panel speaks the core agent runtime's HTTP/SSE contract**, not termd's WebSocket: `AiPanel.svelte` streams from `/v1/sessions/{id}/stream` on `ports.ai_chat` (base URL from the `core.agent-base-url` hostcall) and the guest keeps only `/ai`, `/ai/models` and `/ai/run`. Reason: one agent protocol in core is worth more than a byte-identical upstream panel.

## Order

The sequence across this workplan and [46-upstream-sync](../46-upstream-sync/README.md) is owned by [30-php-exit-roadmap](30-php-exit-roadmap.md). P1.1-P1.3 are done; P2.x runs in waves W3, W4 and W6.

## Package health (measured, not assumed)

`cargo check` and `cargo test` per ported package: all of them are clean. DVault's 17 compile errors were repaired —
the host now exposes `core.machine-id` (`MachineIdResolver`, so the envelope binds to this machine), `vault.rs` gained the
`MasterVault` wrappers `routes.rs` was written against and lost the duplicated `match`, `session.rs` gained
`SessionStore`/`SESSION_HEADER`, `store.rs` moved to the package KV (core settings are read-only from a guest), and
`lib.rs` registers `store`. Tests: 2 unit + 7 crypto parity; clippy clean; the wasm loads and `/status` answers.

## P0 - Setup

### P0.1 Create the GitHub repos and the working checkouts
- **Status:** todo, blocked on GitHub. All checkouts exist on branch `dev` with `origin` and `github` remotes. GitHub repos exist for DTabula, DChitChat, DKit, DLicenseOrg, DMarketIssuance and DMarketGovernance. GitHub's creation rate limit ("You have created too many repositories, too quickly") refused the rest.
- **Remaining:** `gh repo create zenmz/<Name> --private` for **DMarketOps** and **DMarketGoods** only. DMarketCatalog, DMarketOrderApproval, DMarketReleasePublishing, DMarketReseller and DMarketResellerAdmin are folded or removed ([20-dmarket-family](20-dmarket-family.md#not-ported-folded-or-removed)) and get no repo.
- **Deleted:** `zenmz/{DNetAdmin,DSSH,DataTracert,DAndroid}` no longer exist (owner), and their local checkouts are gone.
- **Trap:** never install a port through `POST /api/packages/install` on a dev profile whose install root is this checkout: the installer replaces `plugins/<Name>` and deletes its `.git`. To see a port in the dev app, start it with `DLABS_ENABLE_PACKAGES=<slug>` instead.
- **Change:** for each repo in Scope: `gh repo create zenmz/<Name> --private`; `git clone https://git.dlabs.id/dlabs-os/<Name>.git plugins/<Name>`; `git -C plugins/<Name> remote add github https://github.com/zenmz/<Name>.git`; `git -C plugins/<Name> switch -c dev`.
- **Verify:** `git -C plugins/<Name> remote -v` lists `origin` and `github`; `git -C . status --short plugins/` is empty (core ignores them); `jq .protected plugins/<Name>/manifest.json` is `false` or `null`.
