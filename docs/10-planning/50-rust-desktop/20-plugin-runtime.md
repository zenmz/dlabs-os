# Plugin runtime: package backends as WebAssembly components

How package backends (today PHP service providers) run in the Rust desktop: the WIT contract, host capabilities and permissions, data, extension points, frontend bundles, packaging, and the SDK. Read before porting any package or touching `crates/dlabs-plugin-host`, `crates/dlabs-plugin-sdk`, or `wit/`.

## Why WebAssembly components

- **One artifact for every OS.** A `.wasm` component built once runs on macOS, Windows, and Linux. Native plugins would need a build per OS and architecture plus a toolchain on each publisher's machine.
- **Install without rebuilding the app.** Packages keep their own repos and release cycle (repo rule); DMarket delivers signed artifacts that install at runtime.
- **Isolation.** A guest can only touch what the host hands it. Today a PHP package can read any table and run any command; the WASM host turns that into declared, reviewable permissions.
- **Small P2P payloads.** Typical guests are 1-5 MB, well under the 64 MB blob limit for DMarket delivery.

Rejected alternatives are listed in [70-decisions-and-risks](70-decisions-and-risks.md#rejected-alternatives).

## Runtime model

- **Engine:** `wasmtime` with the component model, `wasmtime-wasi` (WASI 0.2 / `wasm32-wasip2`), and `wasmtime-wasi-http` for the HTTP entry point. Pooling allocator; one `InstancePre` per installed package, compiled once and cached on disk (`Module::serialize`, keyed by package hash + wasmtime version).
- **Instance per call.** Each HTTP request, event, job, or tool call gets a fresh instance from the pool. Guests keep no in-memory state between calls; state lives in their database, key-value store, or files. This keeps calls isolated and lets the host run them concurrently.
- **Limits per call:** memory cap (default 256 MB, manifest may lower or raise to 1 GB), epoch-based deadline (HTTP 30 s, MCP tool 120 s, job 30 min by default, manifest can override within host maxima), fuel disabled.
- **Long work** never blocks a request: the request enqueues a job ([events, jobs, and mailbox](#events-jobs-and-mailbox)) and returns `202` with a job id; progress goes to the UI over realtime channels, as the PHP code does today with queued jobs and broadcasts.
- **Failure isolation:** a trap or timeout ends only that call and returns `500` with an `ApiMessage` key `plugin.guest_failed`; repeated traps are logged with the package slug and version.

## WIT world

The WIT package lives in `wit/dlabsos-plugin/` and is versioned (`dlabsos:plugin@1.0.0`). Breaking changes bump the major version, and the host supports the current and previous major at the same time.

```wit
package dlabsos:plugin@1.0.0;

world package {
  // standard: HTTP requests for /api/plugins/{slug}/* arrive here (path relative to apiBase)
  export wasi:http/incoming-handler@0.2.0;

  export lifecycle;      // install, upgrade(from-version), uninstall, boot
  export events;         // on-event(name, payload-json)
  export jobs;           // run-job(name, payload-json) -> result
  export extensions;     // call(point, method, input-json) -> output-json
  export mcp;            // list-tools() -> list<tool-def>; call-tool(name, args-json) -> tool-result

  import db;             // this package's SQLite: query, execute, batch, transaction
  import kv;             // small key-value settings for this package
  import settings;       // read core settings exposed to packages (locale, display name, ...)
  import files;          // scoped filesystem: package data dir + granted paths
  import process;        // spawn allowlisted programs, stream output, kill
  import http-client;    // outbound HTTP to allowlisted hosts (wasi:http outgoing + policy)
  import p2p;            // mailbox send/receive, doc, feed, blobs, contacts (read), identity
  import realtime;       // publish to a private channel the package owns
  import bus;            // publish package events; enqueue jobs; schedule one-off jobs
  import i18n;           // translate(key, params, locale?) against package + kernel catalogs
  import secrets;        // encrypt/decrypt with the node data key; KeyVault/DVault custody calls
  import licensing;      // get-status, verify-signature, resolve-cert, revoked-cert-ids, root-policy, overview, import-bundle
  import keyvault;       // unlock(role, passphrase) gated by manifest keyvault roles
  import core;           // core entities: projects, workspace tasks, agent mesh, commerce orders
  import packages;       // call extension points; plus list-installed, pack, install, node-capabilities (manage_packages)
  import log;            // structured logs tagged with the package slug
}
```

### Live WIT permissions & hostcalls (`wit/dlabsos-plugin/`)

- **`keyvault` (`keyvault.wit`):** `unlock(role, passphrase)` unlocks a role key envelope on this node; requires `"keyvault": ["<role>"]` (or `"*"` in legacy defaults).
- **`licensing` (`licensing.wit`):** `get-status`, `verify-signature`, `resolve-cert`, `revoked-cert-ids`, `root-policy`, `overview`, and `import-bundle`; enabled via `"licensing": true` (own-slug status is allowed by default).
- **`packages` (`packages.wit`):** cross-package `call` gated by `"packages": [...]`, plus package-admin hostcalls `list-installed`, `pack`, `install`, and `node-capabilities` gated by `"manage_packages": true`.
- **`p2p` (`p2p.wit`):** `mailbox-send`, `mailbox-send-frame`, `doc-get`, `doc-put`, `doc-set-key`, `blob-get`, `blob-has`, `blob-pull`, `blob-send`, `blob-pin`, `identity`, and `contacts`, gated by `"p2p"` (`true` or `{ "mailboxes": [...] }`).

Rules for the WIT:

- **Data crosses the boundary as JSON strings** only where the shape is owned by the package (event payloads, extension calls, job payloads). Core-owned shapes (projects, tasks, agent cards, orders, license status) are typed WIT records so the host can validate them.
- **Every import is a capability.** The host links an import only if the manifest declares the matching permission; otherwise the function returns `error.permission-denied` with the missing permission name. Linking always succeeds, so a package can degrade gracefully when a permission was refused.
- `wasi:filesystem`, `wasi:sockets`, and raw environment access are **not** given to guests; files and network go through `files` and `http-client`, which enforce policy.

## Permissions

Declared in the manifest, shown to the owner at install, stored with the installed package, and enforced on every call.

```json
"server": {
  "component": "server/backend.wasm",
  "wit": "dlabsos:plugin@1.0.0",
  "migrations": "server/migrations",
  "permissions": {
    "process": [{ "program": "git", "args": "any" }, { "program": "docker", "args": ["ps", "inspect", "compose"] }],
    "files": [{ "scope": "projects", "access": "read-write" }],
    "http": ["127.0.0.1:3050", "api.github.com"],
    "p2p": ["mailbox", "doc", "blobs"],
    "core": ["projects:read", "tasks:write", "agent-mesh"],
    "secrets": ["encrypt"],
    "packages": ["dproject:project-tracker"]
  },
  "limits": { "memory_mb": 256, "job_timeout_s": 1800 }
}
```

- **process:** programs are resolved by the host with the same rules as `App\Support\BinaryFinder` (PATH plus known install dirs), never through a shell. `args: "any"` must be justified in the package README. Elevated commands (DWebEnv's `sudo`, `launchctl`) need the `process.elevated` permission and go through the host's privileged helper ([elevated operations](#elevated-operations)).
- **files:** scopes are `data` (package's own dir, always granted), `projects` (project roots from the core `projects` table), `home` (read-only unless asked), or an explicit path chosen by the owner through a host folder picker.
- **http:** host:port allowlist; loopback daemons included explicitly.
- Permission changes on upgrade require the owner's approval before the new version activates.

## Data

- **Own database.** Each package has `packages/{slug}/data.sqlite`. Its migrations are plain SQL files in `server/migrations/NNNN_name.sql`, applied by the host on install/upgrade inside a transaction, tracked in a `_migrations` table in that file. The first migration reproduces the package's current Laravel schema exactly (see [30-migration-strategy](30-migration-strategy.md#package-tables)).
- **Core data access** is through the `core` import only (projects, settings, tasks, agent mesh, orders), never by opening `core.sqlite`. Every package that uses `App\Models\Project` or `Setting` today gets the equivalent typed calls.
- **Cross-package data** (today DCode ↔ DProject reach into each other's classes) goes through `packages.call` against a declared contract, never through the other package's tables.
- **Files** go to `packages/{slug}/files/` (replaces `storage/app/{slug}`), served to the UI through the package's own routes or the host's `/storage` route when the package marks a file public.
- **Uninstall** keeps data by default; "uninstall and delete data" removes the package directory after confirmation.

## Extension points

Core contracts that packages implement today (registries and interfaces) become named extension points. The manifest declares what a package provides; the host calls `extensions.call(point, method, input)`.

| Extension point | Replaces | Shape |
|---|---|---|
| `assistant-scope` | `AssistantScopeRegistry` providers | `context(ref, focus) -> { text, peer_content }` |
| `project-link` | `ProjectLinkRegistry` | links a package entity to a core project |
| `code-root` | `CodeRootRegistry` | resolve source roots for a project |
| `schedule-source` | `ScheduleSources` (DCalendar sources) | list items in a time window |
| `project-tracker` | `Contracts\ProjectTracker` | tracker operations used by agents and DCode |
| `code-workbench` | `Contracts\CodeWorkbench` | workbench operations used by DProject |
| `project-domain-resolver` | `Contracts\ProjectDomainResolver` | domain for a project |
| `installed-surfaces` | `Contracts\InstalledSurfaces` | UI surfaces a package exposes |
| `agent` | `AgentRegistry` cards + capabilities, `IsolatedAnswerer`, `AvailabilitySource`, `FocusState`, `LocalRepoResolver` | agent card, capability handlers, answerers |
| `mailbox-handler` | P2P mailbox listeners (`p2p:listen` bridge) | handle a mailbox message of a declared kind |
| `pinned-blob` | `PinnedBlobRegistry` | blobs the package keeps pinned |

The full list is generated from `app/Contracts`, `app/AgentMesh/Contracts`, `app/AgentMesh/Registry`, and `app/Support/*Registry.php` during task P3.1; each entry gets a WIT interface with typed records.

## Events, jobs, and mailbox

- **Events:** a package subscribes in its manifest permissions (`"permissions": {"events": ["core.project.updated", "dmarket.*"]}`); the host calls `events.on-event(name, payload-json)` (`dlabs_plugin_host::dispatch::spawn_bus_dispatch`). Guests publish their own events with `bus.publish(name, payload)`, which the host names `{slug}.{name}`.
- **Jobs:** `bus.enqueue(job, payload, delay)` stores `{slug}.{job}` in `core_jobs` (manifest needs `"bus": true`); the in-process worker (`start_package_job_worker`, started by `plugin_runtime::start_package_runtime`) calls `jobs.run-job(job, payload)` with `job` without the slug prefix, a 1200 s budget, and up to 3 attempts with 60 s exponential backoff. Scheduled work declared in the manifest (`"schedules": [{ "job": "catch-up", "cron": "*/5 * * * *" }]`) replaces today's artisan oneshot units for packages.
- **Mailbox:** a frame `{type:"mailbox", app, msg_type, id, payload, sender}` is delivered as `events.on-event("p2p.inbound", frame)` to every package with `p2p` granted whose slug equals `app` or that lists `app` in `"permissions": {"p2p": {"mailboxes": [...]}}`; replies go through `p2p.mailbox-send`. An `Err` leaves the frame un-acked for replay (see [mailbox](../../00-reference/50-workspace/70-p2p/40-mailbox.md#rust-core-listener)).

## MCP tools

- `mcp.list-tools` returns name, title, description, input JSON Schema, annotations, and policy flags (for example the `AllowedWithPeerData` attribute today). The host registers them in `dlabs-mcp` under the package namespace and calls `mcp.call-tool`.
- Tool names stay identical to the current `laravel/mcp` names; parity is tested against the recorded tool list ([30-migration-strategy](30-migration-strategy.md#parity-contract-tests)).

## Elevated operations

Some packages run privileged commands (DWebEnv: `sudo`, `launchctl`, nginx/PHP-FPM management). Guests never get a root shell. The host ships a small privileged helper with a fixed command vocabulary (install a launchd/systemd unit from a template, reload a service, write a file under an allowlisted system path). macOS uses `SMAppService`/authorization prompts, Windows a UAC-elevated helper, Linux `pkexec`. Each verb is defined in core with its own tests; packages request verbs, not command lines.

## Native escape hatch

When something truly cannot run as a guest (a PTY, a long-lived socket server, a CPU-heavy native library), the package ships a **sidecar** under the existing manifest `daemon` contract, written in Rust and built per OS. The supervisor runs it; the guest talks to it over loopback HTTP through `http-client`. Use only after showing why a host capability or a core service cannot cover it. PTY and system metrics are core services (`dlabs-pty`, `dlabs-metrics`), so packages do not need sidecars for them.

## Frontend bundles

Today all package frontends are compiled together with the kernel by Vite (`import.meta.glob` over `plugins/*/frontend/main.js`), and Tailwind scans package sources (`@source '../../plugins/**'`). An installed app cannot run Vite, so each package frontend becomes a **prebuilt ES module bundle**:

- **Build:** `dlabs pkg build` runs Vite in library mode on `frontend/main.js`, output `frontend/dist/main.js` (+ chunks) and `frontend/dist/style.css`.
- **Shared modules are external** and resolved by an import map the kernel injects into the shell HTML: `svelte`, `svelte/*`, `@dlabsos/ui`, `@dlabsos/shared`, `@dlabsos/kernel`, `@dlabsos/i18n`, `@lucide/svelte`. The kernel build emits these as stable ES modules. One Svelte runtime instance is required, so packages must never bundle their own `svelte`.
- **Kernel version gate:** the import map is part of the kernel contract; packages declare `compat.min_kernel` as today, and the shared module surface is versioned with it.
- **CSS:** each package compiles its own Tailwind output with `@reference` to the kernel theme so it emits only utilities its sources use, inside the same cascade layers. Duplicate utility rules across packages are identical and harmless.
- **Catalogs:** `frontend/lang/*.json` ship as files and are loaded by the kernel i18n runtime over HTTP instead of `import.meta.glob`.
- **Loading:** `pluginLoader.js` and `widgetLoader.js` switch from `import.meta.glob` to `GET /api/plugins` (manifest list with bundle URLs) and dynamic `import(url)`. `cardRegistry.js` (`frontend/cards.js`) follows the same path. Built-in packages are prebuilt the same way, so there is one loading path.

## Package artifact

`.dlpkg` (zip) replaces `dlabsos-plugin-zip` / `dlabsos-widget-zip`:

```text
manifest.json
README.md
server/backend.wasm          # optional: frontend-only packages have no server part
server/migrations/*.sql
frontend/dist/**             # main.js, chunks, style.css, assets
frontend/lang/*.json
lang/*.json                  # backend catalogs
docs/**                      # optional
sidecar/{os}-{arch}/**       # optional native sidecars (escape hatch)
```

- The artifact hash and signature scheme of `docs/00-reference/60-licensing/30-delivery-and-runtime.md` stay; only `artifact_format` gets the new value `dlabsos-package-v2`. Delivery through DMarket and P2P blobs is unchanged.
- The host verifies signature, manifest hash, WIT version, `compat.min_kernel`, and permissions before activation; activation is atomic (new version directory, then a pointer swap), and the previous version is kept for rollback.

## Guest SDK

`crates/dlabs-plugin-sdk` gives package authors an experience close to the Laravel one:

- `#[dlabs::package]` entry macro generating the WIT exports.
- A router (`Router::new().get("/notes", list).post("/notes", create)`) with extractors for JSON, query, path params, and the request locale.
- `ApiError` producing the `ApiMessage` shape with package-namespaced keys (`dnote::errors.not_found`).
- Thin typed wrappers over every import (`db::query_as::<Note>(...)`, `process::Command::new("git")...`, `p2p::mailbox::send(...)`).
- A test harness (`dlabs_plugin_sdk::testing`) that runs the guest in a real wasmtime host with an in-memory database and fake capabilities, so package tests do not need the desktop app.
- `cargo dlabs new|build|test|pack` (a cargo subcommand in `crates/dlabs-plugin-sdk/cli`) to scaffold, build to `wasm32-wasip2`, run tests, build the frontend, and produce the `.dlpkg`.
