# Engineering rules for the Rust code

Conventions every task in this plan follows: crates and dependencies, errors, async, performance, testing, cross-OS, safety on the production machine, and commits. Read before the first Rust commit; the repo rules in `CLAUDE.md` still apply on top.

## Workspace and crates

- One Cargo workspace at the repo root; crates under `crates/`, binaries under `apps/`, automation in `crates/xtask` (`cargo xtask ...`). No shell scripts for automation: they must run on Windows too.
- Crate names `dlabs-*`, module and file names English `snake_case`.
- A crate owns one domain. Dependencies point downward: `dlabs-core` depends on domain crates; domain crates never depend on `dlabs-core`, `dlabs-http` handlers, or the plugin host. The core crates never depend on a package (repo rule: zero dependency on plugins/widgets).
- Shared versions in `[workspace.dependencies]`; crates use `dep.workspace = true`.
- Workspace lints:

  ```toml
  [workspace.lints.rust]
  unsafe_code = "deny"
  missing_debug_implementations = "warn"
  [workspace.lints.clippy]
  unwrap_used = "deny"
  expect_used = "deny"
  dbg_macro = "deny"
  todo = "deny"
  print_stdout = "deny"
  await_holding_lock = "deny"
  large_futures = "warn"
  ```

  `unsafe` is allowed only in a module that states the reason in one line, with `#[allow(unsafe_code)]` scoped to that module (expected: Windows Job Objects, SQLite authorizer hook, `setrlimit`). Tests may use `unwrap`/`expect` via `#![cfg_attr(test, allow(...))]`.

## Preferred dependencies

| Need | Crate |
|---|---|
| Async runtime | `tokio` |
| HTTP server / client | `axum`, `tower-http`, `hyper`; `reqwest` (rustls) |
| SQLite | `sqlx` (sqlite, runtime-tokio, offline mode) |
| Serialization | `serde`, `serde_json` (`preserve_order` where PHP key order matters), `toml`, `serde_yaml` only in test tooling |
| Errors | `thiserror` in libraries, `anyhow` only in binaries and xtask |
| Logging | `tracing`, `tracing-subscriber`, `tracing-appender` |
| Time | `time` (or `jiff`), never `chrono` and `time` together |
| WASM | `wasmtime`, `wasmtime-wasi`, `wasmtime-wasi-http`, `wit-bindgen` (guests) |
| Desktop | `tauri` 2 and its official plugins |
| MCP | `rmcp` |
| P2P | the existing `iroh` stack |
| Crypto | see [50-porting-playbook](50-porting-playbook.md#crypto) |
| System | `sysinfo`, `portable-pty`, `directories`, `keyring` |

Adding a crate not in this table: check license (`cargo deny`), maintenance (release in the last 12 months), and whether an existing dependency already covers it; say why in the commit.

## Errors and logging

- Library errors are typed enums (`thiserror`); handlers convert them to `ApiError` in one place.
- Every error that reaches the UI has an i18n key; internal detail goes to the log, not the response.
- `tracing` spans per request (method, path, module, package slug), per job, per guest call. No secrets in fields.
- Logs go to `{data_dir}/logs/` with daily rotation and a size cap.

## Async and performance

- Never block the runtime: file and CPU-heavy work in `spawn_blocking`; no `std::thread::sleep` in async code; no locks held across `.await`.
- Avoid needless allocation and copying in hot paths (request routing, proxying, guest dispatch, P2P): borrow, stream, reuse buffers. Stream large bodies; never read a whole upload or response into memory unless the size is capped.
- Measure before optimizing; benchmarks (`criterion`) only for hot paths named in a task.
- Startup budget: the desktop window shows the workspace within 2 s of launch on the development Mac once P1 is done (excluding the legacy sidecar).

## Testing

- Unit tests next to the code; integration tests in `crates/*/tests/`; parity in `tests/contract/`.
- Tests are deterministic: injected clock, seeded randomness, temp dirs (`tempfile`), random free ports. No network beyond loopback.
- Every bug fix comes with a test that fails before the fix.
- Do not test wiring or trivia (that a route is registered, that a struct has a field). Test behavior a user or a peer can observe.
- Never time performance with headless browser automation; hidden tabs throttle timers.
- Test scope follows what changed: `cargo test -p <crate>` while working, `cargo test --workspace` before commit; Laravel suites only for the PHP parts touched.

## Cross-OS

- Paths with `std::path`/`PathBuf`; never join with `/` strings; never assume a drive letter or a case-sensitive filesystem.
- Spawn programs with explicit args; never through `sh -c` or `cmd /c`. Resolve programs like `BinaryFinder` (PATH + known install dirs, `.exe`/`PATHEXT` on Windows).
- Split `PATH` with `std::env::split_paths`.
- Line endings: read both `\n` and `\r\n`.
- CI runs at least Linux; macOS and Windows builds run on their runners when available, and every task touching OS-specific code is verified on that OS by hand until then.

## Comments and docs

- English only. Default: no comments. A comment states a non-obvious WHY in one line; no history, no claims the code does not enforce (same as `CLAUDE.md`).
- Public items of library crates have a one-line doc comment saying what they are for.
- Behavior that becomes live is documented in `docs/00-reference/` in the same commit.

## This machine is production

The development Mac runs the owner's live DLabsOS (Octane on 5758 under launchd, `drunnerd`, `p2pd` with the owner's identity).

- Never stop, restart, unload, or reconfigure the owner's launchd agents, Supervisor, or `drunnerd` without the owner's explicit approval (task P0.9 is the only planned switchover).
- Never run `bin/install.sh`.
- Never open, migrate, or write the live `database/database.sqlite` from Rust code under development. Work on copies in a dev data dir or a git worktree (`../core-rust-dev`) with the dev profile ports (+10000).
- Never reuse the live P2P identity (`storage/daemons/p2p/identity.key`) in a dev instance; dev instances generate their own.
- Secrets (signing keys, updater key, certificates) go into DVault or the OS keychain, never into the repo or logs.
- Browser verification: open your own tabs and close them afterwards; never navigate or close the owner's windows. Visual taste (spacing, colors, animation timing) is judged by the owner.

## Git and commits

- Branch per task: `rust/<task-id>-<slug>`; package ports on `rust-port` in the package repo.
- Several agents may share the worktree: commit with explicit pathspecs; never `git add -A`, `checkout -- .`, `reset --hard`, `clean`, or `stash`.
- Commit messages in English: `feat(rust-core): ...`, `feat(plugin-host): ...`, `port(dnote): ...`, `docs(rust-plan): ...`; body says what and why and lists the verification commands run with their results.
- Kernel UI changes and interactive features get a multi-pass review before commit.
- Push and open a pull request; do not merge your own PR into `main` without review by the owner or a second agent pass.
