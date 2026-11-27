# CLAUDE.md

Guide for Claude Code in this repo (`dlabs-os/core`). Docs index: [`docs/README.md`](docs/README.md).

## Touching X? Read Y

| Touching | Read |
|---|---|
| Architecture, request flow, core boundaries | `docs/00-reference/00-architecture.md` |
| Folder layout, DB schema, runtime paths | `docs/00-reference/10-structure.md`, `20-database.md`, `30-runtime-paths.md` |
| Daemons, process runner, supervisor | `docs/00-reference/35-process-runner.md` |
| Desktop kernel, plugins, widgets, design system, i18n | `docs/00-reference/50-workspace/README.md` |
| P2P (embedded node, mailbox) | `docs/00-reference/50-workspace/70-p2p/README.md` |
| AI Chat providers, Codex home, aichatd contract | `docs/00-reference/55-agent-providers.md` |
| Licensing, trust chain | `docs/00-reference/60-licensing/README.md` |
| Native release, updates, Docker test harness | `docs/00-reference/75-native-release.md`, `80-updates.md`, `70-docker-test-harness.md` |
| One package | `plugins/{Name}/docs/` + its README/CLAUDE.md |
| Docs naming | `docs/00-naming-convention.md` |

## Rules

- **Pure Rust core + Svelte 5 frontend.** Zero PHP/Laravel runtime dependencies.
- **Single-user, localhost.** No auth/RBAC/multi-tenancy. Runs on macOS, Linux, Windows.
- **One UI: the Svelte workspace at `/`** (island architecture). No Blade/Alpine.
- **Domain code belongs to its package, not core.** Core has zero dependency on plugins/widgets; use interfaces, events, or registries. Plugins in `plugins/{Name}/`, widgets in `widgets/{Name}/`.
- **Each custom package has its own repo**; built-in packages live in core (`plugins/`, `widgets/`).
- **Knowledge follows its domain**: package docs and registers in the package repo; core `docs/` covers the platform only.
- **Cross-OS core code.** Native Rust path handling (`PathBuf`), POSIX + Windows cross-compilation.
- **User-facing strings go through `t()`/`ctx.t()`** (`resources/js/kernel/lib/i18n` and `crates/dlabs-i18n`).
- **Commit with explicit pathspecs**; never use blind commands.

## Language & comments

- **Everything is English**: file names, identifiers, comments, test names, messages, docs. Indonesian exists only as a UI locale (`crates/dlabs-i18n/catalogs/id.json`).
- Comments: default **none**; only a non-obvious WHY, **one line**. No history narration.
- Exception: `plugins/DMigrasi/daemon/dmigrasi/` (legacy code and comments).

## Commands

```bash
cargo build --workspace                     # build all Rust binaries and crates
cargo test --workspace                      # run full Rust testsuite
pnpm dev                                    # start Vite frontend dev server (emits public/hot)
pnpm build                                  # build production frontend bundle into public/build/
cargo run -p dlabs-server                   # run DLabsOS headless server binary
cargo run -p dlabs-os                       # run DLabsOS desktop application (Tauri 2)
cargo run -p dlabs-contract -- --target rust tests/contract/kernel/ # run contract test cases

# dlabs-server operator subcommands:
cargo run -p dlabs-server -- package {pack|install|inspect} <path>
cargo run -p dlabs-server -- env init [--app-key <key>]
cargo run -p dlabs-server -- daemon {sync|build}
cargo run -p dlabs-server -- runner status
cargo run -p dlabs-server -- license {gate-check|seed-root-policy}
cargo run -p dlabs-server -- p2p {reload|compact-mailbox}
cargo run -p dlabs-server -- update {check|apply|rebuild}
cargo run -p dlabs-server -- provision <package-name>
cargo run -p dlabs-server -- import <legacy-path>
```

## Architecture in brief

DLabsOS 1.0 is a 100% native Rust system. The server binary (`dlabs-server`) and desktop shell
(`dlabs-os`) mount an Axum HTTP core (`dlabs-http`) over SQLite (`dlabs-db`).
The Svelte workspace at `/` dynamically loads plugins via `pluginLoader.js` and widgets via `widgetLoader.js`.
Package backends run as WebAssembly sandboxes (`dlabs-plugin-host`), P2P messaging runs via
embedded libp2p node (`dlabs-p2p`), and background jobs run via in-process workers (`dlabs-jobs`).
