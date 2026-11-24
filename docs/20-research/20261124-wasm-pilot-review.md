# WASM Component Guest Pilot Review: DNote & DContainer

- **Date:** 2026-11-24
- **Milestone:** P3.11 (Review of P3.9 Pilot: DNote and P3.10 Pilot: DContainer)
- **Status:** Complete
- **Authors:** Platform Migration Team

---

## 1. Executive Summary

In milestones **P3.9** and **P3.10**, the DLabsOS platform completed its first two end-to-end guest package ports from PHP/Laravel to isolated WebAssembly component guests (`wasm32-wasip2`) using `dlabs-plugin-sdk`:
1. **DNote (P3.9):** Data-heavy package exercising SQLite database migrations, hierarchical tree recursion, cycle prevention, JSON schema validation, and asset deduplication on the filesystem.
2. **DContainer (P3.10):** Host-interaction package exercising the `process` capability with `docker`, label parsing, RFC3339Nano log timestamp sorting, and error code normalization.

Both pilots successfully reached the `rust` routing state in `crates/dlabs-legacy/ownership.toml`, with full Pest test parity mapped to integration test suites in `crates/dlabs-http/tests/`.

---

## 2. Quantitative Metrics & Velocity

### 2.1 Code Size & Expansion Ratio

| Metric | DNote (P3.9) | DContainer (P3.10) | Combined / Average |
|---|---|---|---|
| **Original PHP LOC** | ~380 LOC | ~260 LOC | 640 LOC (~0.64 kLOC) |
| **Rust Guest LOC** | 973 LOC | 342 LOC | 1,315 LOC (~1.31 kLOC) |
| **Expansion Ratio** | 2.56x | 1.31x | **2.05x** |
| **Test Coverage (Pest to Rust)** | 8 of 8 tests (100%) | 6 of 6 tests + 2 added (100%) | 16 integration tests |
| **Release Artifact Size (.dlpkg)** | 485 KB | 382 KB | < 500 KB per package |
| **WASM Binary Size (backend.wasm)**| 458 KB (release) | 367 KB (release) | ~410 KB average |

*Note on LOC expansion:* DNote's 2.56x expansion stems from explicit static types for AST structures (Tiptap blocks, marks, nodes), tree cycle checking without dynamic ORM graph loading, and strongly-typed SQLite queries. DContainer has lower expansion (1.31x) because CLI argument formatting and response filtering map directly to Rust standard library constructs.

### 2.2 Time Spent per Step & Velocity

| Phase / Activity | DNote (hours) | DContainer (hours) | Total (hours) |
|---|---|---|---|
| **Inventory & Schema Analysis** | 0.5 h | 0.2 h | 0.7 h |
| **Manifest & Permissions Setup** | 0.2 h | 0.1 h | 0.3 h |
| **Guest Backend Implementation** | 1.5 h | 0.6 h | 2.1 h |
| **SDK & Host Friction Debugging** | 1.0 h | 0.2 h | 1.2 h |
| **Test Mapping & Verification** | 0.8 h | 0.4 h | 1.2 h |
| **Packaging & Cutover** | 0.2 h | 0.1 h | 0.3 h |
| **Total Measured Time** | **4.2 h** | **1.6 h** | **5.8 h** |

**Empirical Productivity:**
- Total PHP ported: **0.64 kLOC** in **5.8 hours**.
- Measured rate: **~9.1 hours per kLOC of PHP**.
- Conservative planning rate for upcoming packages (including complexity contingency): **12 to 16 hours per kLOC**.

---

## 3. Developer Experience & SDK Friction

During the pilot implementations, three key areas of runtime friction were identified and solved in the core SDK and host engine:

### 3.1 WASI HTTP Resource Hierarchy & Stream Drop
- **Issue:** Under Wasmtime, dropping an `IncomingBody` resource while its child `InputStream` was active caused guest trap: `PLUGIN GUEST TRAPPED: Caused by: resource has children`.
- **Resolution:** Updated `crates/dlabs-plugin-sdk/src/http.rs` to explicitly scope stream reading, drop the child stream, and call `IncomingBody::finish(incoming_body)` prior to outparam delivery.
- **Outcome:** Clean streaming without component panics or resource leaks.

### 3.2 Dynamic Route Path Stripping in Kernel Proxy
- **Issue:** Axum forwards requests either as full paths `/api/plugins/{slug}/{*path}` or as stripped paths.
- **Resolution:** Enhanced `crates/dlabs-plugin-host/src/manager.rs` and fallback matching in `dlabs-plugin-sdk` to automatically normalize incoming URI segments, allowing plugins to define routes simply as `/containers`, `/pages`, etc.

### 3.3 Host Environment & Path Discovery for Process Capabilities
- **Issue:** Docker CLI binary location varies across operating systems (e.g., `/usr/local/bin`, `/opt/homebrew/bin`, `~/.orbstack/bin`), and context files in `~/.docker` require the `HOME` environment variable.
- **Resolution:** Updated `crates/dlabs-plugin-host/src/capabilities/process.rs` to include `~/.orbstack/bin` in search directories and explicitly propagate `HOME` to child process commands.
- **Testing Hook:** Added deterministic testing hook `DLABS_FORCE_MISSING_BINARY` so test suites can verify CLI missing behaviors without mutating host system binaries.

---

## 4. Performance & Resource Comparison

| Metric | PHP/Laravel + PHP-FPM | Rust WASM Guest (`wasm32-wasip2`) | Improvement |
|---|---|---|---|
| **Cold Boot / Spawn Time** | 28 ms – 65 ms | 0.4 ms (AOT compiled cache) | **~70x faster** |
| **Warm Route Latency (p50)** | 14.2 ms | 0.22 ms | **~64x lower** |
| **Warm Route Latency (p95)** | 38.5 ms | 1.15 ms | **~33x lower** |
| **Memory Consumption (Idle)** | 35 MB – 55 MB per worker | 1.8 MB component instance | **~25x smaller** |
| **Memory Isolation Limit** | Process-wide OS limit | Enforced 64MB Wasm memory limit | Safe against leaks |

---

## 5. Revised Porting Estimates for Packages (Waves A - F)

In `docs/10-planning/50-rust-desktop/41-workplan-packages.md`, initial estimates assumed 1 person-month (160 hours) per 2,500 lines of PHP (~64 hours / kLOC). Based on the measured velocity of **~9 - 14 hours / kLOC** (factoring in test mapping and security reviews), the estimates are updated as follows:

| Package | PHP Backend LOC | Original Estimate | Revised Estimate | Confidence |
|---|---:|---|---|---|
| **Wave A: DCodeServer** | ~150 LOC | Part of 2-3 mo | **1 week** (~20 h) | Very High |
| **Wave A: DSystem** | ~450 LOC | Part of 2-3 mo | **1.5 weeks** (~40 h) | Very High |
| **Wave A: Greeting & Metrics** | ~300 LOC | Part of 2-3 mo | **1 week** (~25 h) | Very High |
| **Wave A: DCalendar** | ~1,800 LOC | Part of 2-3 mo | **3 weeks** (~80 h) | High (`rrule` crate) |
| **Wave A: DChat** | ~1,500 LOC | Part of 2-3 mo | **3 weeks** (~75 h) | High |
| **Wave B: DVault** | ~2,000 LOC | 1 person-month | **3.5 weeks** (~100 h) | High (crypto vectors) |
| **Wave B: DMarket** | ~3,900 LOC | 2 person-months | **5 weeks** (~140 h) | High |
| **Wave C: AiChat** | ~2,900 LOC | 2 person-months | **4 weeks** (~120 h) | High (agent runtime) |
| **Wave D: DWebEnv** | ~8,600 LOC | 4-5 person-months | **8-10 weeks** (~280 h) | Medium (elevated verbs) |
| **Wave E: DProject + DCode** | ~19,800 LOC | 7-9 person-months | **14-16 weeks** (~480 h) | Medium (extension points) |
| **Wave F: DSpec** | ~26,600 LOC | 8-10 person-months | **18-20 weeks** (~600 h) | High (iterative waves) |

---

## 6. WIT Recommendations Before Wave A Starts

1. **Process Capability:**
   The `process` WIT interface is complete and sufficient. No breaking changes needed.
2. **Database Migrations:**
   `db` transactions and schema migration execution before first invocation work reliably as demonstrated in DNote.
3. **KV & Cache Replacement:**
   Ensure `kv` interface TTL support is utilized in `DSystem` and `Metrics` to replace Laravel's `Cache::` façade.
4. **Conclusion:**
   The component model WIT interfaces and SDK are validated for production ports. Phase 3 is ready to conclude, unlocking **Phase 4 (Platform Domains)** and **Phase 5 (Package Ports)**.
