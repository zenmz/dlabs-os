# Plugin ports: independent plugins (P1)

Plugins that depend on no other plugin. Rules, layout and order: [README](README.md). Upstream heads are the shallow clones in `../plugin-upstream/<Name>`.

### P1.1 DTabula — lightweight MariaDB/PostgreSQL browser
- **Status:** done. `github.com/zenmz/DTabula` `93c36b5`: `daemon/dtabula` (Rust sidecar on sqlx, loopback 3055, eleven operations, identifier and single-statement guards), the guest proxy with the five MCP tools, 12 guest + 6 sidecar tests, end-to-end against a throwaway PostgreSQL 16.
- **Remaining:** the window renders an empty tree in the browser build although `/api/plugins/dtabula/databases` answers correctly; the frontend is unchanged from upstream, so the defect is upstream's to fix.
- **Upstream:** `fa8ad41`. 742 PHP lines, 11 routes (databases, tables, structure, rows read **and** write: create/drop/truncate table, insert/update/delete row, `POST /query`), 6 MCP tools (`ListDatabases`, `ListTables`, `TableStructure`, `BrowseRows`, `RunQuery`, plus `Concerns`), no migrations, no tests, 1 150 Svelte lines.
- **Rust target:** `plugins/DTabula/{src,frontend,manifest.json}`.
- **Change:**
  - The PHP opens remote databases with PDO. A WASM guest has no MySQL/PostgreSQL driver and no raw sockets, so the connection work runs in a Rust sidecar `daemon/dtabulad` (`sqlx` with `mysql` + `postgres`, loopback HTTP, token-auth like the other sidecars) and the guest proxies to it through `http_client`.
  - Keep the read-only guard of `RunQueryTool` (same statement allow-list, one statement) and the row/page limits; the table and row writes take the same identifier validation the controller applies.
  - Sidecar wiring is available today: the supervisor runs a manifest `daemon.build` step through `sh -c` (`crates/dlabs-supervisor/src/watcher.rs::build_command`), so `"runtime": "rust"` plus a `cargo build --release` step is enough; no core change is needed.
  - Port the six MCP tools with their names and schemas.
- **Tests to port:** none upstream. Add sidecar tests against a SQLite-in-memory stand-in for the row paging and the read-only guard.
- **Depends on:** P0.1.
- **Verify:** `cargo test --manifest-path plugins/DTabula/Cargo.toml`, `cargo test --manifest-path plugins/DTabula/daemon/dtabulad/Cargo.toml`, wasm build, frontend bundle; manual: browse a local Postgres table.

### P1.2 DChitChat — DeepSeek chat with personas
- **Status:** done. `github.com/zenmz/DChitChat` `0c238da`: guest crate with `Env`/`HostEnv`/`MockEnv`, 11 parity tests, one SQLite baseline, encrypted key through `secrets`, DeepSeek through `http_client`, both MCP tools; the Laravel sources and `provision.sh` are gone.
- **Upstream:** `5eb322d`. 920 PHP lines, 13 routes, 2 MCP tools (`AskDeepSeek`, `ListPersonas`), 7 migrations (personas, sessions, messages, settings, memory summary, last-read), no tests.
- **Rust target:** `plugins/DChitChat/{src,server/migrations/0001_baseline.sql,frontend,manifest.json}`.
- **Change:** fold the 7 migrations into one baseline (the `drop_default_persona_id` step means the column never appears); the DeepSeek call goes through the `http_client` capability with `permissions.http.outbound` = the DeepSeek API host; the API key stays in `secrets` (encrypt/decrypt), never in a response.
- **Tests to port:** none upstream. Add guest tests for session/message ordering, the memory summary update, and `GET settings` reporting `has_api_key` without the key (an empty `api_key` on update keeps the stored one, as `SettingsController` does).
- **Depends on:** P0.1.
- **Verify:** `cargo test --manifest-path plugins/DChitChat/Cargo.toml`, wasm build, frontend bundle.

### P1.3 DKit — component gallery for developers
- **Status:** done. `github.com/zenmz/DKit` `07e92d3`: manifest `frontend.dist`/`frontend.css` with the committed bundle (`backend` kept like the frontend-only built-ins), the import test, README trial path; renders 108/108 entries in the Rust workspace.
- **Upstream:** `e0f6c8a`. Frontend only (2 437 JS + 1 334 Svelte lines), no PHP, no routes.
- **Rust target:** `plugins/DKit/{frontend,manifest.json}`; no backend crate.
- **Change:** keep `"backend"` (a missing `backend.wasm` loads as no backend, as for DNotify and DSystem) and add `frontend.dist`; point the gallery at the components the kernel exports today (`@dlabsos/ui` gained `DialogHeader/Content/Footer`, `ListPane`, `ListSection` in S1.x), and fail the gallery build when an example imports a component that no longer exists.
- **Tests to port:** none. Add one JS test that every gallery entry resolves to an export of `resources/js/kernel/components/ui/index.js`.
- **Depends on:** P0.1.
- **Verify:** `node scripts/build-package-frontend.mjs plugins/DKit`, the new JS test; manual: open DKit and preview every entry.

### P1.4 DNetAdmin — LAN scanner and quarantine
- **Status:** dropped. Owner decision: not ported. The protocol facts below stay for reference only.
- **Protocol facts measured from the Go sources** (`daemon/dnetadmin`, 3 241 lines):
  - HTTP on `127.0.0.1:{PORT}` with a token in the query (EventSource cannot send headers), an Origin allowlist, and endpoints `/healthz` (no auth), `/info`, `/interfaces`, `/hosts`, `/ports?ip=&ports=`, `/stream?cidr=` (SSE: `start`, `progress`, `host`, `done`), `/quarantine/{arm,disarm,status,target}`.
  - The token is created by the daemon at `{RUNTIME}/token` (0600); the guest hands it to the browser through `GET /config`.
  - ICMP runs on `socket(AF_INET, SOCK_DGRAM, IPPROTO_ICMP)` — no root, and on macOS `recvfrom` returns the IP header, so the payload starts at `IHL*4`.
  - ARP comes from `arp -an`; vendors from `data/oui.tsv` (863 KB, `prefix<TAB>vendor`); ports from a TCP connect scan with a `parsePortSpec` (`80,443`, `1-1024`); hostnames from an mDNS PTR query to `224.0.0.251:5353` for `d.c.b.a.in-addr.arpa`, with `mdns_blocked` reported when the kernel refuses.
  - Quarantine spawns `/usr/local/libexec/dnetadmin/arp-guard` through `sudo -n` and drives it over stdin, one command per line: `add <ip> <mac>`, `del <ip>`, `heal <ip>`, `ping`, `quit`, each answered `ok` or `err <reason>`; a 2 s heartbeat keeps it alive, the helper heals every target when the heartbeat stops, and `max_seconds` (default 3600) disarms the session.
  - PIN policy stays in core: the guest calls `POST /api/lock/verify` and `GET /api/lock/status` (both throttled) — but a guest has no base URL for the core, so add `core.lock-status`/`core.verify-lock-pin` hostcalls to `CoreProvider` instead of letting a package read `lock_pin`.
- **Steps:**
  1. Sidecar `daemon/dnetadmin` in Rust: netinfo (`ifconfig`/`route -n get default`/`networksetup -getairportnetwork`), `arp -an` parsing, ICMP sweep, mDNS PTR, port scan, OUI table via `include_bytes!`, the HTTP surface above with token + CORS + SSE.
  2. Quarantine module: the `arp-guard` handshake with the heartbeat, dead-man handling and `max_seconds`; test the parser and the state machine against a fake helper script before touching a real network.
  3. Core: `CoreProvider::lock_status` and `CoreProvider::verify_lock_pin` (WIT `core` interface + HTTP provider + SDK), reusing `dlabs_http::lock` so the throttle and Argon2 stay in one place.
  4. Guest: the eleven routes (config, hosts index/observe/update/ports/destroy, quarantine status/arm/disarm/quarantine/release), two migrations folded into one baseline, append-only `dnetadmin_quarantine_log`, both Pest tests ported.
- **Trap:** never run a real quarantine against the owner's LAN in a test. Drive `arp-guard` with a fake script that records stdin.
- **Original task text:**
- **Upstream:** `7cc8362`. 894 PHP + 3 241 Go lines, 11 routes, 2 migrations (hosts, quarantine), 4 tests, daemon `dnetadmind` (ICMP via datagram socket, ARP table, mDNS names, port scan, quarantine through the root `arp-guard` helper).
- **Rust target:** `plugins/DNetAdmin/{src,server/migrations,frontend,manifest.json}` plus `daemon/dnetadmind` (Rust sidecar).
- **Change:** port `dnetadmind` to Rust (`socket2` for ICMP datagram sockets, `/usr/sbin/arp` and `route` read with array args, mDNS through the same library the P2P node uses); keep `arp-guard` as the only root part and keep it out of the package (installed by `provision.sh`, called with `sudo -n`); guest proxies to the sidecar. macOS needs the "Local Network" permission for `.local` names — keep the `mdns_blocked` status.
- **Tests to port:** the 4 Pest tests as guest tests; the Go `_test.go` files as sidecar tests (5 test files across DNetAdmin, DSSH and DataTracert).
- **Depends on:** P0.1. Check that `crates/dlabs-supervisor` builds and runs a `runtime: "rust"` package daemon; if not, that support is a core task first.
- **Verify:** both `cargo test` runs, wasm build, frontend bundle; manual: scan the LAN and open one host.

### P1.5 DSSH — SSH client with SFTP and port forwarding
- **Status:** dropped. Owner decision: not ported.
- **Upstream:** `10825c7`. 2 901 PHP + 2 042 Go lines, 37 routes, 2 migrations, 24 tests, daemon `dsshd` (persistent remote terminals, SFTP, forwards).
- **Rust target:** `plugins/DSSH/{src,server/migrations,frontend,manifest.json}` plus `daemon/dsshd` (Rust sidecar on `russh` + `russh-sftp`).
- **Change:** host/key manager and snippets in the guest (keys encrypted with `secrets`); sessions, SFTP and forwards in the sidecar with the same WebSocket frames the frontend speaks today; forwards bind to loopback only.
- **Tests to port:** the 24 Pest tests (guest) and the Go tests (sidecar).
- **Depends on:** P0.1, the same `runtime: "rust"` check as P1.4.
- **Verify:** both `cargo test` runs, wasm build, frontend bundle; manual: connect to a test host, open SFTP, add a forward.

### P1.6 DataTracert — trace one user across related databases
- **Status:** dropped. Owner decision: not ported.
- **Upstream:** `6c211dc`. 2 695 PHP + 771 Go lines, 29 routes, 6 migrations, 6 tests, 2 console commands, daemon `datatracertd` (queries PostgreSQL/MySQL/SQLite).
- **Rust target:** `plugins/DataTracert/{src,server/migrations,frontend,manifest.json}` plus `daemon/datatracertd` (Rust sidecar on `sqlx`).
- **Change:** projects/machines/connections/entries/services stay in the guest DB; query execution moves to the sidecar; the two artisan commands become guest jobs.
- **Tests to port:** the 6 Pest tests and the Go tests.
- **Depends on:** P0.1. Shares the remote-database sidecar pattern with P1.1; build P1.1 first and reuse its connection code as a small shared crate only if both need the same code.
- **Verify:** both `cargo test` runs, wasm build, frontend bundle.

### P1.7 DAndroid — Android ecosystem manager and headless APK builder
- **Status:** dropped. Owner decision: not ported.
- **Upstream:** `81e7dcd`. 5 086 PHP lines, 69 routes, 7 migrations, 24 tests, 1 command, a scheduled PHP daemon `dandroid-proxy-renew` (`artisan dandroid:proxy-renew` every 6 h).
- **Rust target:** `plugins/DAndroid/{src,server/migrations,frontend,manifest.json}`.
- **Change:** builder and device actions call external tools through the `process` capability (allow-list the exact programs in `permissions.process`); the 6-hour renewal becomes a guest job, scheduled by the manifest-driven schedule that core still lacks (see the gaps in the 46 README) — until then the task stays open with that item under **Remaining**.
- **Tests to port:** the 24 Pest tests.
- **Depends on:** P0.1; the core package-job schedule for the renewal.
- **Verify:** `cargo test --manifest-path plugins/DAndroid/Cargo.toml`, wasm build, frontend bundle.

## Notes
- Sizes and heads come from the shallow clones on this machine; re-read the head (`git -C ../plugin-upstream/<Name> pull --ff-only`) before porting.
- A sidecar is justified only by a capability WASM lacks (driver, raw socket, PTY, long-lived session). Everything else stays in the guest.
