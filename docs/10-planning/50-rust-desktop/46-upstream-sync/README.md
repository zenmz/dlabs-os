# Workplan: upstream sync S0-S9

Port the upstream Laravel commits that landed after the 1.0 parity sync into the Rust rewrite: core `684a272..57d0e9d` (28 commits) and the newest commits of the DCode, DSpec, DProject and DVault repos. Read this file first, then the area file of the task you take. Task fields and the definition of done follow [45-workplan-upstream-parity](../45-workplan-upstream-parity.md) and [the plan README](../README.md#how-an-agent-executes-this-plan).

## Upstream ranges

| Repo | Rust checkout | Upstream ref | Range to port | Commits |
|---|---|---|---|---|
| core | `.` (branch `dev`) | `../core-ori/core` (`main`, `git.dlabs.id/dlabs-os/core`) | `684a272..fb19def` | 32 |
| DCode | `plugins/DCode` | remote `origin/main` | `58ba7c1..9c3221c` | 13 |
| DSpec | `plugins/DSpec` | remote `origin/main` | `e219056..2c7b48c` | 11 |
| DProject | `plugins/DProject` | remote `origin/main` | `20a53d6..8211a5c` | 4 |
| DVault | `plugins/DVault` | remote `origin/main` | `4e23713..5395743` | 3 |
| DCodeServer, DContainer, DWebEnv, DNote | `plugins/*` | remote `origin/main` | none | 0 |

Read core upstream with `git -C ../core-ori/core show <sha>` and `git -C ../core-ori/core diff 684a272 57d0e9d -- <paths>`. Read a plugin upstream with `git -C plugins/X diff <base> origin/main -- <paths>`. Refresh first with `git -C ../core-ori/core pull --ff-only` and `git -C plugins/X fetch origin`; if upstream moved past the range above, add tasks for the new commits before porting.

## Area files

| File | Tasks | Scope |
|---|---|---|
| [10-kernel-ui](10-kernel-ui.md) | S1.x | Desktop kernel UI (`resources/js`, `resources/css`), widget layout backend, DSystem/DNotify/widget frontends |
| [20-ai-agents](20-ai-agents.md) | S2.x | AiChat background turns, Codex under its own `CODEX_HOME`, agent provider reference doc |
| [30-platform](30-platform.md) | S3.x | Installer slug guard, post-install reload, KeyVault unlock throttle, commerce order state, process env, release/CI, reference docs |
| [40-dmarket](40-dmarket.md) | S4.x | DMarket App Store: storefront assets, payment channels, publisher submission, discovery, offer versions, free offers, order frames, UI, harness, plan docs |
| [50-dcode](50-dcode.md) | S5.x | DCode: AI chat panel, multi-provider tasks, orchestrator, skills, PathGuard, editor/terminal UI |
| [60-dspec-dproject-dvault](60-dspec-dproject-dvault.md) | S6.x-S9.x | DSpec audit/fold/generator, DProject AI Chat tools and PageHeader, DVault three-pane layout, storefront assets in every package |

## Rules for the executing agent

- **Port, don't invent.** Upstream PHP/Python/Go is the behavior spec; the Rust code is where it lands. Match response shapes, status codes, validation messages and i18n keys. Never return hardcoded or simulated data; if something cannot work yet, fail honestly (error status or `unavailable`) and write it in the task's **Remaining**.
- **No PHP, Python or Go comes back.** Upstream daemons map to Rust: AiChat/agent drivers → `crates/dlabs-agent`; runner and resident processes → `crates/dlabs-supervisor`, `crates/dlabs-jobs`; P2P → `crates/dlabs-p2p`; package PHP → the package WASM guest (`plugins/X/src`, `widgets/X/src` on `crates/dlabs-plugin-sdk`). Mapping table: [50-porting-playbook](../50-porting-playbook.md).
- **Frontend is shared.** The Svelte UI is the same code as upstream, so most frontend files port by patch. Per file the area docs say `apply clean` (`git apply` of the upstream diff succeeds), `copy new` (file added upstream), or `manual merge` (the Rust side changed the same file; keep both). Recipe for a clean file:
  ```bash
  git -C ../core-ori/core diff 684a272 57d0e9d -- <file> > /tmp/p.diff && git apply /tmp/p.diff
  ```
- **Migrations are append-only:** new `plugins/X/server/migrations/NNNN_*.sql` or `widgets/X/server/migrations/NNNN_*.sql`; never edit an applied file.
- **Tests:** port the meaningful upstream tests (`tests/**`, `plugins/X/Tests`, `widgets/X/Tests`, daemon tests, `__tests__/*.test.js`) as Rust or JS tests that call the real code. A failing test is fixed in the code unless upstream proves the test wrong.
- **Repos:** `plugins/{DCode,DSpec,DProject,DVault,...}` are their own git repos; commit there. Push to `github` (`zenmz`) only; never push to `origin` (`git.dlabs.id`, shared org). Never `git stash`, `git reset --hard`, `git checkout -- .` or `git clean`. Commit with explicit pathspecs.
- **Builds:** `unset CARGO_TARGET_DIR`, then `export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`. Disk is tight: `cargo clean` before a full workspace test. Package backend: `CARGO_TARGET_DIR=$PWD/target/wasm-plugins cargo build --release --target wasm32-wasip2 --manifest-path <pkg>/Cargo.toml`, then copy the `.wasm` to `<pkg>/server/backend.wasm` (or `cargo dlabs pack`). Frontend: `pnpm build`; JS tests with `node --test <file>` or `pnpm test:js`.
- **Status discipline:** set a task to `done` in the commit that completes it and write the why in the commit body; a task stays `todo` while any **Remaining** item is open. When a task lands, move its behavior into `docs/00-reference/` (or the package docs) and keep the reference doc in the same commit.

## Priority order

| Order | Tasks | Why first |
|---|---|---|
| 1 | S3.1 | Installer can overwrite another package's folder (data loss) |
| 2 | S1.1, S1.2 | Kernel UI primitives every package frontend below depends on |
| 3 | S2.x | AiChat owner turns hold the web request; Codex reads the user's global `~/.codex` |
| 4 | Rest of S1.x, S3.x | User-visible desktop behavior and platform parity |
| 5 | S4.x | DMarket App Store (largest block; schema first) |
| 6 | S5.x-S9.x | Package repos; their UI tasks depend on S1.1/S1.2 |

## Pre-existing gaps that block tasks

Found while planning; these are faked or missing in the Rust port today, outside the upstream range. The tasks that need them say so.

| Gap | Evidence | Blocks |
|---|---|---|
| DSpec backend is a skeleton: generators, audits, members, tags, drift, sync return fixed JSON | `plugins/DSpec/src/routes.rs` (S6.0 lists each handler) | S6.0-S6.3 |
| DCode has no task worker: nothing calls `/agent/runnable-tasks`; claim has no compare-and-swap; orphan release returns `released: 0` | `plugins/DCode/src/routes_tasks.rs` | S5.1, S5.2 |
| `dlabs-server p2p reload` only prints | `apps/server/src/p2p_cli.rs` | S3.3; U1.1 in [45-workplan-upstream-parity](../45-workplan-upstream-parity.md) relies on it |
| DProject MCP takes the project from the model or the first project, trusts a model-supplied `tainted`, and `dproject_write` / `apply_proposal` report success without writing | `plugins/DProject/src/mcp.rs`, `routes.rs` | S7.1 |
| DProject manifest still runs `php artisan dproject:notify-due` | `plugins/DProject/manifest.json` | S7.4 |
| No manifest-driven schedule for package jobs | `crates/dlabs-plugin-host` | S6.3, S7.4 |
| D13 removed `dcode.audit_repo`, so DSpec audits between Rust nodes stay `unavailable` until the owner decides | [70-decisions-and-risks](../70-decisions-and-risks.md) | S6.2 |

## S0 - Baseline

### S0.1 Refresh upstream and confirm the ranges
- **Status:** done
- **Done:** upstream core moved to `fb19def` (4 more commits) and DCode to `9c3221c` (1 more); their work is S1.10, S4.11-S4.13 and S5.9. The other plugin repos are unchanged since the plan was written.
- **Change:** pull `../core-ori/core`, fetch `origin` in each plugin repo, compare with the table above; add tasks for any newer upstream commit to the matching area file.
- **Verify:** `git -C ../core-ori/core log --oneline 57d0e9d..origin/main`, `git -C plugins/X log --oneline <head>..origin/main` are empty or covered by tasks.

### S0.2 Green baseline
- **Status:** todo
- **Change:** start from a passing tree: core `e05c686` or later.
- **Verify:** `cargo test --workspace --no-fail-fast`, `pnpm build`, `pnpm test:js`, and `cargo test --manifest-path plugins/X/Cargo.toml` for DCode, DSpec, DProject, DVault.
