# Workplan: package ports P5, service removal P6, final cutover P7

Executable task list for porting every package backend to a WASM guest, removing the Go/Python/PHP runtimes, and shipping the Rust-only release. Platform phases are in [40-workplan-platform](40-workplan-platform.md); task fields and rules are the same.

## Package inventory

Measured on the development node; re-measure before starting a package ([00-current-state](00-current-state.md#re-measuring)). "Built-in" packages (`"protected": true`) live in the core repo; the rest have their own repo on `git.dlabs.id` and are ported there.

| Package | Kind | Repo | Backend PHP | Frontend | Routes | MCP tools | Daemons | Wave |
|---|---|---|---:|---:|---:|---:|---|---|
| DNote | plugin | own | ~380 | ~1,500 | 12 | - | - | pilot (P3.9) |
| DContainer | plugin | own | ~260 | ~690 | 4 | - | - | pilot (P3.10) |
| DCodeServer | plugin | own | ~150 | ~340 | 3 | - | code-server (stays external) | A (P5.1 done) |
| DSystem | plugin | built-in | ~450 | ~1,030 | 11 | 3 | - | A (P5.1 done) |
| Greeting | widget | built-in | small | ~200 | 2 | - | - | A (P5.1 done) |
| Metrics | widget | built-in | small | ~890 | 1 | 2 | metricsd → core (P2.3) | A (P5.1 done) |
| DCalendar | plugin + widget | built-in | ~1,800 | ~1,730 | 14 | - | - | A (P5.1 done) |
| DChat | plugin | built-in | ~1,500 | ~6,840 | 13 | - | - | A (P5.1 done) |
| DVault | plugin | own | ~2,000 | ~1,550 | 26 | - | - | B (P5.2 done) |
| DMarket | plugin | built-in | ~3,900 | ~1,320 | 11 | - | - | B (P5.3 done) |
| AiChat | widget | built-in | ~2,900 | ~2,590 | 16 | 4 | aichatd (Python) | C (P5.4 done) |
| DWebEnv | plugin | own | ~8,600 | ~8,560 | 91 | 45 | - (uses Supervisor, nginx, launchd) | D (P5.5 done) |
| DProject | plugin | own | ~13,300 | ~14,020 | 85 | 5 | oneshot schedule | E (P5.6 done) |
| DCode | plugin | own | ~6,500 | ~6,210 | 71 | 7 | termd → core (P2.4), dcode-agent and audit deleted | E (P5.6 done) |
| DSpec | plugin | own | ~26,600 | ~17,410 | 99 | 6 | dspec-catch-up schedule | F (P5.7 done) |

Packages not installed on the development node (DMigrasi, DKit, DAndroid, DNetAdmin, SimCardBackup, and any other repo in the `dlabs-os` organization) follow the same template in task P5.12.

## Package port template

Every package task below means these steps, in the package's repo on branch `rust-port` unless it is built-in:

1. **Inventory** (into the PR description): routes, controllers, services, models and tables, migrations, jobs, schedules, commands, events and listeners, mailbox kinds, MCP tools, core contracts used, other packages used, config keys, translations, shell commands, outbound HTTP, crypto, files under `storage/app/{slug}`.
2. **Permissions**: write the manifest `server.permissions` from the inventory; justify every `process` entry and any `args: "any"` in the README.
3. **Schema**: `server/migrations/0001_baseline.sql` equal to the package's current tables (dump from a freshly migrated database), then later migrations only for new changes.
4. **Parity suite**: `tests/contract/{slug}/` cases until the coverage gate passes on `--target laravel`; MCP `tools/list` snapshot.
5. **Port**: Rust guest with `dlabs-plugin-sdk`, following [50-porting-playbook](50-porting-playbook.md). Map every Pest test to a contract case or a Rust test.
6. **Frontend**: switch to the prebuilt `frontend/dist` build (P3.7); no UI behavior change.
7. **Cutover**: shadow, switch, data move, soak, per [30-migration-strategy](30-migration-strategy.md#cutover-procedure-one-module).
8. **Release**: `cargo dlabs pack`, signed `.dlpkg`, tag in the package repo; update its README (backend now Rust, permissions) and `docs/`.
9. **Delete PHP** after the soak period: provider, controllers, models, migrations, Pest tests, `composer`-related files in the package.

Estimate per package = PHP backend lines × the hours-per-kLOC measured in P3.11 (`docs/20-research/20261124-wasm-pilot-review.md`): ~9.1 hours/kLOC empirical (~12-16 hours/kLOC planning factor with test mapping and review).

## P5 - Package ports

### P5.1 Wave A: small packages
- **Status:** done
- **Depends on:** P3.11
- **Do:** port DCodeServer (keep code-server as a supervised sidecar), DSystem, Greeting, Metrics widget backend (data from the core metrics service), DCalendar plugin and widget (recurrence rules: replace `rlanvin/php-rrule` with the `rrule` crate and add parity cases for every recurrence pattern the UI offers), DChat (mailbox kinds, encrypted `keys`, call signaling routes; WebRTC stays in the browser).
- **Estimate:** 2-3 person-months.

### P5.2 Wave B: DVault
- **Status:** done
- **Depends on:** P5.1, P4.2
- **Do:** port with crypto vectors for every envelope and sealed item; existing vaults open with the same passphrase; zero-copy secrets in memory (`zeroize`).
- **Estimate:** 1 person-month.

### P5.3 Wave B: DMarket
- **Status:** done
- **Depends on:** P5.1, P4.1, P4.3, P3.8
- **Do:** port the market store, release publish/verify, delivery, mirrors, 9 commands (classify as in P4.7); switch delivered artifacts to `dlabsos-package-v2` and let the installer (P3.8) consume them.
- **Estimate:** 2 person-months.

### P5.4 Wave C: AiChat
- **Status:** done
- **Depends on:** P2.6, P4.5
- **Do:** port the widget backend (sessions, memory, recall, turn taint, assistant scope) onto the core agent runtime; delete `aichatd`; keep the `ctx.assistant` embed contract.
- **Estimate:** 2 person-months.

### P5.5 Wave D: DWebEnv
- **Status:** done
- **Depends on:** P3.5 (elevated verbs), P5.1
- **Do:** port in sub-modules recorded here when started (projects and processes; Supervisor config generation; nginx and PHP-FPM; databases; certificates and hosts; 45 MCP tools). Every `sudo`/`launchctl` call becomes an elevated verb in core with its own tests. Windows and Linux behavior of each verb is defined before porting it.
- **Estimate:** 4-5 person-months.

### P5.6 Wave E: DProject and DCode together
- **Status:** done
- **Depends on:** P2.4, P2.6, P4.4
- **Do:** define the `project-tracker` and `code-workbench` extension contracts first (they replace direct class use between the two packages), then port both packages in parallel sub-modules, switch them in the same cutover window. DCode's git operations use the `process` capability; its agent workers move onto the core agent runtime (`dcode-agent`, `dcode-audit` deleted).
- **Estimate:** 7-9 person-months.

### P5.7 Wave F: DSpec
- **Status:** done
- **Depends on:** P4.1, P4.4, P5.6
- **Do:** port in sub-modules recorded here when started (documents and SRS model; mesh and invites; crypto envelopes and blob seal with vectors; sync and catch-up schedule; exports; MCP tools). Largest package: plan its own shadow period per sub-module.
- **Estimate:** 8-10 person-months.

### P5.12 Packages outside the development node
- **Status:** todo
- **Depends on:** P3.11
- **Do:** list every package repo in the `dlabs-os` organization, add a row per package to the inventory table above, and create a port task per package following the template. DMigrasi's Go daemon (Indonesian legacy code, read its own `CLAUDE.md`) becomes a Rust sidecar or guest depending on what it does.

## P6 - Remove Go, Python, and PHP runtimes from the node

### P6.1 Server image and test harness
- **Status:** todo
- **Depends on:** P2.1, P2.5
- **Read:** `docs/00-reference/70-docker-test-harness.md`, `docs/00-reference/72-container-image.md`
- **Do:** build `apps/server` into a small image (distroless or Alpine, non-root), switch the four-peer harness and `.gitea/workflows/build-image.yml` to it once all packages used by the harness are ported; keep the legacy image buildable until P7.

### P6.2 Native release pipeline
- **Status:** todo
- **Depends on:** P0.8
- **Do:** replace `core:bundle` and `.gitea/workflows/build-bundle.yml` with Tauri builds (desktop) and `cargo build --release` cross targets (server); signed update manifests published per channel (`stable`, `beta`).

### P6.3 Remove Go and Python daemons
- **Status:** todo
- **Depends on:** P2.3, P2.4, P2.5, P5.4, P5.6
- **Do:** delete `daemons/drunner`, the metrics and terminal Go daemons, and the Python workers from their packages; remove their manifest daemon blocks; update `docs/00-reference/35-process-runner.md` and `21-package-daemons.md`.

## P7 - Final cutover

### P7.1 Database split
- **Status:** todo
- **Depends on:** every P5 task
- **Do:** produce `core.sqlite` from the legacy database (package tables already moved; drop Laravel framework tables), generate the Rust baseline migration from the final schema, make `dlabs-db` the only schema owner.

### P7.2 Importer
- **Status:** todo
- **Depends on:** P7.1
- **Read:** [30-migration-strategy](30-migration-strategy.md#import-from-an-existing-install)
- **Do:** finish the first-launch importer and `dlabs-server import`; test it against copies of real installs (the development node, a Windows node, a Docker peer).
- **Acceptance:** after import, P2P endpoint id, contacts, licenses, vault access, and every package's data are present; the self-check passes.

### P7.3 Remove Laravel
- **Status:** todo
- **Depends on:** P7.2
- **Do:** delete `app/`, `routes/`, `config/`, `bootstrap/`, `database/migrations`, `lang/*.php` (JSON catalogs stay), `composer.*`, `artisan`, `vendor` handling, `tests/` PHP suites (contract suite stays, running `--target rust` only), `crates/dlabs-legacy`; Vite config without `laravel-vite-plugin`; update `CLAUDE.md` commands.

### P7.4 Documentation
- **Status:** todo
- **Depends on:** P7.3
- **Do:** rewrite `docs/00-reference/` for the Rust system (architecture, structure, database, runtime paths, process runner, plugins, MCP, release, updates), delete obsolete docs, move adopted decisions from [70-decisions-and-risks](70-decisions-and-risks.md) into their owning reference docs, and delete this planning folder (history stays in Git).

### P7.5 Release 1.0
- **Status:** todo
- **Depends on:** P7.3, P6.2
- **Do:** signed installers for macOS and Windows, server binaries for Linux, release notes, owner sign-off.
