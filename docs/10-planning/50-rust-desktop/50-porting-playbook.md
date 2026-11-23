# Porting playbook: Laravel to Rust

Step-by-step recipe for porting one module (a kernel route group, a core service, or a package backend) and the mapping from every Laravel feature in use to its Rust equivalent. Read every time before a port task; the traps section lists the differences that break parity most often.

## Recipe

1. **Read the module end to end** before writing anything: routes file, controllers, form requests, services, models (casts, accessors, relations, `$hidden`, `$appends`, `toArray` overrides), resources/transformers, events and listeners, jobs, commands, config, translations, and its Pest tests. Note every external effect (files, processes, HTTP, P2P, broadcasts).
2. **Write the inventory** in the PR description (template in [41-workplan-packages](41-workplan-packages.md#package-port-template)).
3. **Write parity cases first**, including error paths and empty states, until the coverage gate passes on `--target laravel`. Use recording mode to bootstrap cases from real UI use, then clean them up.
4. **Port the data layer**: row structs matching columns, queries in `sqlx::query_as!` (core) or the SDK `db` wrappers (packages), and a serializer per response shape that reproduces Laravel's JSON exactly.
5. **Port services**, then handlers. Keep function boundaries close to the PHP ones so reviewers can compare side by side; Rust idioms inside a function are fine.
6. **Port tests**: each Pest test becomes a contract case or a Rust test. List the mapping.
7. **Run both targets**, fix differences, then follow the cutover procedure ([30-migration-strategy](30-migration-strategy.md#cutover-procedure-one-module)).

## Laravel to Rust mapping

| Laravel | Rust | Notes |
|---|---|---|
| Route + controller method | axum handler (core) / SDK router handler (package) | Same path, method, status. Route model binding miss → `404` with the same `ApiMessage` key the PHP code produces (check: Laravel default is `{ "message": "No query results for model [...]" }` unless the app overrides it). |
| `FormRequest` / `$request->validate()` | `validator`-style struct + a small `validate()` fn per request | Reproduce the `422` body: `{ "message": "...", "errors": { "field": ["..."] } }` with the same translated messages and the "(and N more errors)" suffix rule. Rule order matters: Laravel reports the first failing rule per field. |
| Eloquent model | plain struct + `sqlx::FromRow` | No ORM. Relations become explicit queries; eager loads become one extra query with `WHERE id IN (...)`, never N+1. |
| `$casts` | conversions in the row → response mapping | `boolean` → `true/false` (SQLite stores 0/1); `array`/`json` → `serde_json::Value` or typed; `datetime` → see dates; `encrypted` → `dlabs-crypt`; enums → `serde` enums with the same string values. |
| `$hidden`, `$visible`, `$appends`, accessors | the response serializer | Write one `impl Serialize` (or a DTO) per response shape and test it against recorded JSON. |
| Timestamps (`created_at`, `updated_at`) | set explicitly in insert/update queries | Stored as `Y-m-d H:i:s` text in UTC. |
| JSON date output | `time` crate, format `YYYY-MM-DDTHH:MM:SS.ffffffZ` | Laravel's default `serializeDate` emits microseconds and `Z`. Check the model for custom `serializeDate` or `$dateFormat`. App timezone is UTC. |
| `SoftDeletes` | `deleted_at` filter in every query | One model uses it today; grep before assuming none. |
| `->paginate()` / `simplePaginate()` | explicit `LIMIT/OFFSET` + Laravel paginator JSON (`data`, `links`, `meta` or flat keys depending on usage) | Copy the exact shape from a recorded response. |
| `DB::transaction` | `pool.begin()` … `commit()` | Same boundaries as the PHP code. |
| Migrations | SQL files | See [20-plugin-runtime](20-plugin-runtime.md#data) for packages and P1.1 for core. |
| `Cache::` (file store) | `moka` in-process cache (core) / `kv` with TTL (packages) | Nothing relies on cache persistence across restarts today; verify per call site. |
| `config('x.y')`, `env()` | typed fields in `dlabs-config` / package `kv` or manifest | No string lookups. |
| `__()` / `trans()` | `dlabs-i18n` / SDK `i18n::t` | Keep keys and `:param` placeholders. |
| `ApiMessage` | `ApiError` | Same `message`, `key`, `params`. |
| Events / listeners | `dlabs-events` / manifest `subscribes` + guest `on-event` | Synchronous listeners stay synchronous (called before the response) unless they were `ShouldQueue`. |
| Queued jobs | `dlabs-jobs` / `bus.enqueue` | Keep retry count and timeout. |
| Broadcasting (`broadcast()`, `ShouldBroadcast`) | `dlabs-realtime` / `realtime.publish` | Same channel names, event names (`broadcastAs`), payload (`broadcastWith`). |
| Artisan command | classify per P4.7 | |
| `Process::run([...])` | `tokio::process::Command` (core) / `process` capability (packages) | Never `sh -c`. Program resolution as `BinaryFinder`. Same working dir, env, timeout. |
| `Http::` client | `reqwest` (core) / `http-client` capability (packages) | Same timeouts; same error mapping when the daemon is down. |
| `Storage::` / `storage_path()` | paths from `dlabs-config` / `files` capability | Data dir, not the source tree. |
| `Str::uuid()`, `Str::ulid()`, `Str::random()` | `uuid` v4 / `ulid` / `rand` with the same alphabet and length | |
| `Hash::make` / `check` | `bcrypt` crate, `$2y$` prefix, same cost | |
| `Crypt::` | `dlabs-crypt` | See [30-migration-strategy](30-migration-strategy.md#laravel-encrypted-data). |
| `sodium_*` | `libsodium-sys-stable`, or audited pure-Rust crates with matching algorithms (`chacha20poly1305` XChaCha20-Poly1305 IETF, `ed25519-dalek`, `x25519-dalek`, `blake2`, `argon2`) | Byte-identical output is required; see crypto below. |
| `json_encode` | `serde_json` | Watch flags: `JSON_UNESCAPED_SLASHES`, `JSON_UNESCAPED_UNICODE`, `JSON_PRESERVE_ZERO_FRACTION`. Default PHP escapes `/` and non-ASCII. Canonical encodings used in signatures must match byte for byte. |
| PHP arrays as maps | `serde_json::Map` with `preserve_order` or `IndexMap` | Key order is part of the output; PHP keeps insertion order. An empty PHP array encodes as `[]`, not `{}`. |
| MCP tool class | `rmcp` tool (core) / guest `mcp` export | Same name, description, schema, annotations. |

## Crypto

Signed and encrypted formats are compatibility surfaces: P2P peers, licenses, vaults, and DSpec envelopes produced by PHP must verify and open in Rust, and the reverse, while mixed-version nodes coexist.

- **Vectors first.** Before porting a crypto function, extend `xtask crypto-vectors` so PHP emits inputs, keys, nonces (fixed), and outputs as JSON. Rust tests read the same files.
- **Canonical encodings** (`Canonical`, `SignedStruct`, `DomainSeparation`) are ported first, tested on every vector, and reused; never re-implement them per module.
- **No new algorithms during the port.** Same primitives, same parameters (Argon2 ops/mem limits, nonce sizes, AAD layout).
- **Secrets in memory** use `zeroize`/`secrecy` types; never log them; redact in `Debug`.

## Traps that break parity

- PHP integer-like strings: SQLite returns what was stored; Laravel may return `"1"` or `1` depending on casts. Copy the recorded JSON type.
- `null` versus missing key: Laravel includes `null` attributes unless hidden. Use `#[serde(skip_serializing_if)]` only where PHP omits the key.
- Float formatting: PHP prints `1.0` as `1` unless `JSON_PRESERVE_ZERO_FRACTION`.
- Sorting: SQLite without `ORDER BY` is not stable; if PHP relied on insertion order, add `ORDER BY id` and record that it matches.
- Case-insensitive `LIKE` in SQLite is ASCII-only, same as before; do not "fix" it during the port.
- Time: compare times in UTC; `now()` in tests must be injectable (`Clock` trait) to make cases deterministic.
- Validation messages come from `lang/{locale}/validation.php`; the port must use the same catalog entries.
- Request locale: the UI sends its locale; error messages must be translated in the same language as before.
- Large responses and streaming: keep SSE event names and `retry:` lines identical.

## Review checklist (before asking for review)

- Inventory complete; every item accounted for in the code or marked obsolete with a reason.
- Coverage gate green on both targets; Pest mapping listed.
- No `unwrap`/`expect` outside tests; errors carry context.
- No blocking calls inside async code; no shell strings.
- Permissions (packages) are minimal and justified.
- Docs updated: workplan status; package README for packages.
