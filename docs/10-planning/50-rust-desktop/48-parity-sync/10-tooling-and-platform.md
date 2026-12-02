# R0-R1: parity tooling and platform prerequisites

## R0 - Tooling and baseline

### R0.1 Refresh upstream and confirm the refs
- **Status:** done
- **Done:** DCode (`ed32e6d`), DNote (`376a6e7`), DProject (`79f6485`), and DSpec (`0763e5f`) match the README table. `../core-ori/core` moved from `5489788d` to `6930ad55`: PR #17 (`ebd306e6`, `84c72d1c`, `aa9a40ec` — system-settings role lookup & trusted `protected` flag) is tracked as `K9` in [50-core-packages](50-core-packages.md); PR #18 (`5c72eb54` — Windows native PHP/Python/drunnerd installer and `core:plugin-release`) has no package/kernel UI parity target.
- **Change:** `git -C ../core-ori/core pull --ff-only`; `git -C plugins/DCode fetch upstream`; `git -C plugins/DNote fetch upstream`; `git -C plugins/DProject fetch origin`; `git -C plugins/DSpec fetch origin`. Compare heads with the README table. For each new upstream commit add a task to the matching area file (same fields as the others) before porting anything.
- **Verify:** `git -C plugins/DCode log --oneline ed32e6d..upstream/main`, `git -C plugins/DNote log --oneline 376a6e7..upstream/main`, `git -C plugins/DProject log --oneline 79f6485..origin/main`, `git -C plugins/DSpec log --oneline 0763e5f..origin/main`, `git -C ../core-ori/core log --oneline 6930ad55..main` are empty or covered by new tasks.

### R0.2 Parity script and allowlist
- **Status:** done
- **Rust target:** new `scripts/parity/check.mjs`, `scripts/parity/packages.json`, `scripts/parity/__tests__/check.test.js`, `docs/10-planning/50-rust-desktop/48-parity-sync/allowlist.json`; `package.json` script `"parity": "node scripts/parity/check.mjs"`.
- **Change:**
  - `packages.json` maps each package to its local folder and its upstream source: a git dir plus ref (`{"repo": "plugins/DCode", "ref": "upstream/main", "prefix": ""}` for package repos, `{"repo": "../core-ori/core", "ref": "main", "prefix": "plugins/DChat/"}` for built-ins and widgets, `{"repo": "../core-ori/core", "ref": "main", "prefix": "resources/js/"}` for the kernel). Read upstream through `git ls-tree -r` and `git cat-file`, never the upstream working tree.
  - **Frontend check:** compare blob hashes (`git hash-object` on the local file against the upstream tree entry) for every file under `frontend/` (minus `dist/`) and the frontend catalogs. Report `upstream-only`, `local-only`, `differs`, each marked `allowed` when [allowlist.json](allowlist.json) has the entry. `--files a,b` limits the check to a task's files. `--diff <file>` prints `git diff --no-index` of upstream against local.
  - **Manifest check:** compare the user-visible keys listed in the README (`name`, `version`, `description`, `icon`, `category`, `storefront`, `settings`, `i18n`, windows, widget surfaces) and print differing keys.
  - **Route check:** parse upstream `routes.php` (`Route::get|post|put|patch|delete|match`, nested `Route::prefix(...)->group(...)`, `{param}` and `{param?}`) and the Rust side (`add_route!(r, get, "...")`, `.get("...")`, `concat!` prefixes in the package `src/`, and for core-served packages `crates/dlabs-http/src/router.rs` `.route("...")`). Normalize parameters to `:x` and strip the package prefix. Report missing and Rust-only routes.
  - **Stub check:** list Rust handlers whose argument is `_req` (or unused) and whose body is one `Response::json(&json!(...))` / `Response::status_json(..)` constant, excluding honest `503 unavailable` answers.
  - Output a Markdown summary per package; `--json` for machines; exit code 1 when any unexplained frontend difference, missing route or stub remains for the selected scope.
  - `allowlist.json`: `[{"package": "DCode", "file": "frontend/api.js", "reason": "...", "task": "DC9"}]`. Starts empty; tasks add entries with a reason naming the Rust host difference.
- **Tests to port:** none upstream. Add `check.test.js` for the parts that can silently lie: nested PHP prefix groups, `{param?}`, `match([...])`, Rust `concat!` prefixes, and an allowlisted file not counted as a failure.
- **Verify:** `node --test scripts/parity/__tests__/check.test.js`; `pnpm parity --package DCode` lists `frontend/App.svelte` as `differs` and `GET /git/repos` as missing.

### R0.3 Baseline report
- **Status:** done
- **Depends on:** R0.2
- **Change:** run `pnpm parity --all --json > /tmp/parity.json` and write the per-package counts (frontend differs/upstream-only, manifest keys, missing routes, stubs) into a table at the end of this file under **Baseline**. Update the table at the end of every wave.
- **Verify:** the table exists and its DCode row shows the 20 stubs listed in the README.

## R1 - Platform prerequisites

### R1.1 P2P topic docs reach the package that joined them
- **Status:** done
- **Done:** added `doc-join`, `doc-delete`, `doc-put-many` (chunked at 100 entries), and `doc-entries` to `p2p.wit`, `dlabs-plugin-sdk`, and `dlabs-plugin-host` (gated by `permissions.p2p`); persisted `topic -> slug` in `p2p_doc_topics` (`0004_p2p_doc_topics.sql`, cleaned up on uninstall); updated `dispatch_p2p_frame` and `P2pInbound` to deliver `type: "change"` frames to the joining owner with replay on guest failure.
- **Upstream:** `../core-ori/core` `app/Services/P2pService.php` (`docJoin`, `docPut`, `docPutMany`, `docDelete`, `docEntries`), `app/Events/P2pInboundEvent.php` (doc `change` payload `{type:"change", topic, key, value}`); consumers `plugins/DNote` `Listeners/DNoteDocListener.php`, `plugins/DProject` `Support/DocSync.php`.
- **Rust target:** `crates/dlabs-plugin-sdk/wit/dlabsos-plugin/p2p.wit`, `crates/dlabs-plugin-sdk/src/capabilities/mod.rs` (`p2p::doc`), `crates/dlabs-plugin-host/src/` (host functions and `dispatch.rs`), `crates/dlabs-p2p/src/doc.rs` (already emits `change`).
- **Change:**
  - WIT and SDK: add `doc-join(topic, peers: list<string>)`, `doc-delete(topic, key)`, `doc-put-many(topic, entries: list<tuple<string,string>>)`, `doc-entries(topic) -> list<tuple<string,string>>` (upstream `P2pService::{docJoin,docDelete,docPutMany,docEntries}`). Each maps to the existing `dlabs-p2p` doc operations; no new wire format.
  - Ownership: `doc-join` records `topic -> slug` in the host (persisted in the core DB so it survives restarts); uninstalling the package drops its rows. Topics are opaque hashes upstream (`sha256("dnote:"+uid)`), so ownership comes from the join, not from a prefix.
  - Dispatch: `dispatch_p2p_frame` accepts `type: "change"` and delivers it as `p2p.inbound` to the owner of `topic` only. A guest failure keeps the change for replay like a mailbox frame.
  - Permission: the manifest flag `permissions.p2p` gates every new function; no new permission key.
- **Tests to port:** host test that a joined topic's `change` reaches only its owner and survives a restart of the host; SDK test of `doc-entries` round trip.
- **Depends on:** none. Blocks DN1-DN3, DP3, DP4.
- **Verify:** `cargo test -p dlabs-plugin-host`, `cargo test -p dlabs-p2p doc`.

### R1.2 Host readers for battery and AI usage
- **Status:** done
- **Upstream:** `widgets/Battery/Readers/{Mac,Linux,Windows}BatteryReader.php`, `Support/Plist.php`, `Tests/Feature/BatteryTest.php` + `fixtures/ioreg-battery.xml`; `widgets/AiUsage/Readers/{Claude,Codex,Antigravity,OpenCode}Reader.php`, `Services/UsageAggregator.php`, `Support/UsagePaths.php`, `Tests/Feature/AiUsageTest.php` (commits `af6832c4`, `bdc34d32`).
- **Rust target:** `crates/dlabs-metrics` (battery: `ioreg -rn AppleSmartBattery -a` on macOS, `/sys/class/power_supply` on Linux, WMI `Win32_Battery` on Windows) and a new `crates/dlabs-metrics/src/ai_usage.rs` (or `crates/dlabs-agent` if the paths live there); core routes in `crates/dlabs-http/src/router.rs` next to `/api/metrics/info`, at the upstream paths and shapes.
- **Change:** port each reader with its parsing; the AI usage reader reads only the exact upstream paths (D-R3). Unknown or missing data is `null` with a `reason`, never a made-up number.
- **Tests to port:** `BatteryTest` (use the `ioreg-battery.xml` fixture), `AiUsageTest` per provider with fixture files in a temp home.
- **Depends on:** D-R3. Blocks W2, W3.
- **Verify:** `cargo test -p dlabs-metrics`, `cargo test -p dlabs-http --test battery_ai_usage_test`.

## Baseline

Updated after R2a (`2026-12-02`, `pnpm -s parity --all --json`):

| Package | Equal | Differs | Upstream-only | Local-only | Manifest keys | Missing routes | Stubs |
|---|---|---|---|---|---|---|---|
| DCode | 33 | 21 | 6 | 1 | version | 5 | 20 |
| DProject | 131 | 46 | 14 | 0 | none | 3 | 36 |
| DNote | 6 | 7 | 9 | 0 | version, description | 10 | 0 |
| DSpec | 132 | 3 | 0 | 0 | version, i18n | 0 | 0 |
| DCalendar | 18 | 1 | 0 | 0 | settings | 0 | 0 |
| DChat | 54 | 49 | 35 | 0 | none | 1 | 0 |
| DMarket | 12 | 13 | 0 | 0 | settings | 24 | 1 |
| DNotify | 6 | 0 | 0 | 0 | none | - | 0 |
| DSystem | 9 | 5 | 17 | 0 | role | 3 | 0 |
| AiChat | 15 | 3 | 0 | 0 | settings | 0 | 0 |
| AiUsage | 0 | 0 | 8 | 0 | name, version, description, settings, i18n, surfaces | 1 | 0 |
| Battery | 0 | 0 | 7 | 0 | name, version, description, i18n, surfaces | 1 | 0 |
| DCalendarWidget | 6 | 0 | 0 | 0 | none | - | 0 |
| Greeting | 3 | 1 | 0 | 0 | settings | 0 | 0 |
| Metrics | 3 | 5 | 0 | 0 | settings | 0 | 0 |
| NotifyBell | 4 | 0 | 0 | 0 | none | - | 0 |
| kernel | 213 | 46 | 19 | 16 | - | - | - |
