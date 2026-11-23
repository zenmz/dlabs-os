# Migration strategy: strangler, data, parity, cutover

How the system moves from Laravel to Rust without a big-bang switch: the strangler proxy, which side owns which data at each moment, how parity is proven, how a module is cut over and rolled back, and how existing installs are imported. Read before porting any route, table, job, or tool.

## Principles

1. **Always shippable.** After P0 the desktop app is releasable at every merge. A module moves to Rust only when its parity suite passes; until then Laravel serves it.
2. **The UI does not change during a port.** Same paths, same JSON, same status codes, same error keys. A UI change is a separate task after cutover.
3. **One writer per table at a time** for package tables; shared core tables follow the schema-freeze rule below.
4. **Port, then improve.** No refactors, renames, or behavior fixes inside a port task. Found a bug? Reproduce it in the parity suite as current behavior, port it as is, and file the fix as a follow-up task.
5. **Rollback is configuration, not a revert.** Every cutover can be switched back to Laravel by config until its legacy code is deleted.

## Strangler proxy

```mermaid
sequenceDiagram
  participant UI as Webview / browser
  participant R as Rust core :5758
  participant L as Legacy Laravel :5760 (sidecar)
  UI->>R: GET /api/plugins/dnote/pages
  alt route owned by Rust and module enabled
    R-->>UI: Rust handler response
  else otherwise
    R->>L: same request (headers, body, streaming)
    L-->>R: response (streamed)
    R-->>UI: response unchanged
  end
```

- **Ports.** Rust takes `5758` (the origin every daemon allowlists). Laravel moves to `127.0.0.1:5760` (Octane, `--host=127.0.0.1`), supervised as a sidecar by the Rust supervisor during P0-P6. Reverb keeps `8081` until `dlabs-realtime` replaces it (P1).
- **Forwarding** (`crates/dlabs-legacy`): `hyper` client, keep-alive pool, full streaming both ways (SSE and chunked bodies must not be buffered), all headers kept except hop-by-hop ones, `X-Forwarded-For/Proto/Host` added. `Host` and `Origin` are passed unchanged so Laravel's origin guard keeps working.
- **Ownership table.** `crates/dlabs-legacy/ownership.toml` lists, per module, the route patterns Rust owns and the module state:

  ```toml
  [module.kernel-window-layout]
  routes = ["GET /api/window-layout", "PUT /api/window-layout"]
  state = "rust"        # legacy | shadow | rust

  [module.package-dnote]
  routes = ["* /api/plugins/dnote/**"]
  state = "shadow"
  ```

  - `legacy`: always forward.
  - `shadow`: forward to Laravel and return its response, and replay `GET` requests against Rust in the background, diffing the two responses into `{data_dir}/logs/shadow-diff.jsonl`. Mutating requests are never replayed. Use shadow for a few days of real use before switching.
  - `rust`: Rust handles it.

  `config.toml` `[legacy] force_legacy = ["package-dnote"]` overrides the file at runtime for rollback without a rebuild.
- **Recording mode** (development only, `DLABS_RECORD=1`): every proxied JSON exchange is written to `tests/contract/recorded/{module}/` with secrets redacted (`Authorization`, cookies, fields named `*password*`, `*secret*`, `*token*`, `*key*`). Recorded exchanges seed new parity cases; they are reviewed before commit and never committed with real personal data.

## Data ownership during the migration

### Shared legacy database

- Until P7, core tables stay in the existing SQLite file, which both Laravel and Rust open in WAL mode with `busy_timeout = 5000`. Rust sets `PRAGMA foreign_keys = ON` per connection, as Laravel does.
- **Schema freeze for shared tables:** Laravel migrations stay authoritative for core tables until P7. A Rust module that needs a schema change also adds the Laravel migration, so both sides and the PHP tests agree. Rust reads the schema through `sqlx` offline metadata regenerated after each such change (`cargo sqlx prepare --workspace`).
- **Laravel framework tables** (`migrations`, `jobs`, `failed_jobs`, `job_batches`, `cache`, `cache_locks`, `sessions`, `password_reset_tokens`) are not ported; they are dropped at P7.

### Package tables

- A package's tables move to `packages/{slug}/data.sqlite` at that package's cutover (step 6 of the cutover procedure). From then on, Laravel never touches them: the package's PHP provider is disabled.
- **Packages that call each other's PHP classes cut over together** (today DCode ↔ DProject). Before such a wave, check with `rg 'App\\Plugins\\{Other}' plugins/{Name}` (or `App\\Widgets\\`) for every package in the wave.
- **Core code never reads package tables** (repo rule). If a ported core module is found reading one, that is a bug in the current code: record it and route it through an extension point.

### Laravel-encrypted data

Columns with casts `encrypted` / `encrypted:array` and direct `Crypt::encryptString` values use Laravel's format: `base64(json { iv, value, mac, tag })`, AES-256-CBC, `mac = HMAC-SHA256(key, iv_b64 || value_b64)`, key = `APP_KEY` (base64 after the `base64:` prefix), plus any `APP_PREVIOUS_KEYS` for decryption.

- `crates/dlabs-crypt` implements **both encrypt and decrypt** of this format, without PHP serialization (casts and `encryptString` do not serialize). Values written by `encrypt()` with serialization (`s:N:"...";`) are detected and decoded for the scalar case; anything else is an error naming the column.
- The format is kept as the at-rest format after the migration, so no data is re-encrypted and `APP_KEY` stays the node data key, moved into the OS keychain by the importer.
- Known users (re-check during P1.6): core `projects.db_password`, DWebEnv `db_password`, DSpec `key_encrypted` and invite payloads, DChat `keys` (`encrypted:array`), DVault and core direct calls. Sodium-based formats (DSpec envelopes, DVault, KeyVault, licensing) are ported byte-for-byte with test vectors produced by the PHP code (see [50-porting-playbook](50-porting-playbook.md#crypto)).

## Parity contract tests

The parity suite proves that Rust answers exactly as Laravel does.

- **Location:** `tests/contract/{module}/*.yaml` (language-neutral), runner `crates/dlabs-contract` (binary `dlabs-contract`).
- **Case format:**

  ```yaml
  name: create page under parent
  fixture: dnote/basic.sql          # loaded into a fresh database before the case
  request:
    method: POST
    path: /api/plugins/dnote/pages
    headers: { Content-Type: application/json, X-Requested-With: XMLHttpRequest }
    body: { title: "Child", parent_id: 1 }
  expect:
    status: 201
    json:
      id: "<int>"
      title: Child
      parent_id: 1
      created_at: "<iso8601>"
    db:
      - sql: SELECT count(*) AS n FROM dnote_pages WHERE parent_id = 1
        rows: [{ n: 2 }]
  ```

  Matchers: `<int>`, `<string>`, `<uuid>`, `<iso8601>`, `<any>`, `<absent>`; arrays match in order unless `unordered: true`.
- **Targets:** `dlabs-contract --target laravel` starts `php artisan serve` on a throwaway copy with the fixture loaded; `--target rust` starts `apps/server` with the same fixture in a temp data dir. A case passes only if it passes on both.
- **Route coverage gate:** `dlabs-contract coverage --module X` compares cases against `php artisan route:list --json` for that module's patterns. A module cannot switch to `rust` until every route has at least one case for its success path and one for each error status it can return.
- **Pest tests:** every Pest test of a module is either translated into contract cases (HTTP-level behavior) or into Rust unit/integration tests (service-level behavior). The port task lists the mapping in its PR so no test is silently dropped.
- **MCP:** a recorded `tools/list` snapshot per server plus `tools/call` cases in the same YAML format (`request.mcp: { tool, arguments }`).
- **Realtime:** cases may assert broadcast events (`expect.broadcast: [{ channel, event, data }]`), captured by a test subscriber.

## Cutover procedure (one module)

1. **Inventory.** List the module's routes, controllers, services, models/tables, jobs, commands, events, listeners, MCP tools, config keys, and translations. Write it into the task's PR description.
2. **Parity suite.** Write cases until the coverage gate passes on `--target laravel`.
3. **Port.** Implement in Rust following [50-porting-playbook](50-porting-playbook.md). Run the suite on `--target rust` until green.
4. **Shadow.** Set the module to `shadow` on the development node, use the feature for real (the owner or the agent through the browser), and check `shadow-diff.jsonl` is empty for that module. Minimum one working day of use for kernel modules and packages with heavy daily use.
5. **Switch.** Set `state = "rust"`. Jobs, schedules, listeners, and MCP tools of the module switch in the same change (the PHP ones are disabled by a `legacy.disabled_modules` list Laravel reads at boot).
6. **Move data (packages only).** Stop writes to the package (switch already done), copy its tables into `packages/{slug}/data.sqlite`, verify row counts and per-table checksums (`SELECT` ordered by primary key, hashed), then rename the originals to `_legacy_{table}` instead of dropping.
7. **Soak.** Keep the PHP code and `_legacy_` tables for at least two weeks of use. Rollback in this window: `force_legacy`, copy rows changed since the switch back (the cutover task provides the script), drop the package database.
8. **Delete.** Remove the module's PHP code, Pest tests (now covered by contract and Rust tests), Laravel routes, and `_legacy_` tables. Update docs.

## Import from an existing install

The first launch of the desktop app (and `dlabs-server import`) imports a legacy install. It never modifies the source.

- **Detect:** default path `~/Dlabs/DApps/core`, or chosen by the owner; validated by `artisan`, `.env`, and `database/database.sqlite`.
- **Steps (each idempotent, logged, and reported in a summary dialog):**
  1. Read `.env`; move secrets (`APP_KEY`, `APP_PREVIOUS_KEYS`, `REVERB_APP_*`, `AICHAT_MCP_TOKEN`, `P2P_TURN_SECRET`, Unsplash key) into the keychain and the rest into `config.toml`.
  2. Copy the SQLite database with the online backup API (safe while Laravel runs), split it into `core.sqlite` and per-package files using the ownership map from `docs/00-reference/20-database.md`, drop framework tables, verify counts and checksums.
  3. Copy P2P state from `storage/daemons/p2p/` (identity and encryption keys keep the node's endpoint id, so contacts and licenses stay valid).
  4. Copy key custody files (KeyVault envelopes, `storage/dvault/`) unchanged; they remain encrypted by their own passphrases.
  5. Copy package files from `storage/app/{slug}` to `packages/{slug}/files/`, metrics history, AI chat memory, and code-server user data.
  6. Install the packages present in `plugins/` and `widgets/` from their `.dlpkg` releases (or a local build for packages not yet released), keeping their enabled state.
- **Verification:** after import, the app runs a self-check (open every database, decrypt one value per encrypted column, list P2P contacts, list installed packages) and shows failures before the owner continues.
- The old install keeps working until the owner removes it; they must not run at the same time because both bind `5758` and the P2P identity. The importer stops the old runner and Laravel processes after asking.
