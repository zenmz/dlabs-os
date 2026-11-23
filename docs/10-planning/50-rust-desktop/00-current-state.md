# Current state: what the rewrite replaces

Inventory of the system the Rust desktop replaces, measured on the core repo plus the packages installed on the development node (2026-11-23). Use it to size work, to find every contract the new system must keep, and to plan data import. Numbers are non-blank lines and will drift; re-measure with the commands at the end before relying on a figure.

## Components today

| Component | Technology | Size | Fate |
|---|---|---:|---|
| Core backend (`app/`, `routes/`, `config/`, `bootstrap/`, migrations) | PHP 8.3+, Laravel 13, Octane (FrankenPHP; RoadRunner on Windows) | ~27,300 | Ported to Rust crates |
| Package backends (plugins + widgets) | PHP, Laravel service providers | ~68,600 | Ported to WASM guests ([20-plugin-runtime](20-plugin-runtime.md)) |
| PHP tests (Pest) | 361 test files | ~50,000 | Become parity contract tests + Rust tests |
| Desktop kernel UI (`resources/js/kernel/`) | Svelte 5, Vite 8, Tailwind 4 | ~25,400 | Kept; built once into the app |
| Package frontends | Svelte 5 | ~65,000 | Kept; built per package ([20-plugin-runtime](20-plugin-runtime.md#frontend-bundles)) |
| P2P kernel `p2pd` (`daemons/p2p/`) | Rust, iroh, Automerge, axum | ~12,400 | Becomes a library crate run in-process |
| Process runner `drunnerd` (`daemons/drunner/`) | Go | ~7,400 | Replaced by an in-process Rust supervisor |
| Package daemons | Go (metrics, terminal), Python (AI chat, coding agent, audit), Node (code-server) | ~5,000 own code | Go/Python ported; code-server stays an external sidecar |

Core `app/` breakdown: AgentMesh ~5,200, Support ~5,100, Licensing ~2,800, Services ~2,800, Console ~2,100, Http ~1,700, Mcp ~1,300, KeyVault ~700, Listeners ~500, Models ~400, Commerce ~240, Events/Contracts/Providers/Jobs ~400.

Package backends (PHP, excluding tests): DSpec ~26,600, DProject ~13,300, DWebEnv ~8,600, DCode ~6,500, DMarket ~3,900, AiChat widget ~2,900, DVault ~2,000, DCalendar ~1,800, DChat ~1,500, DSystem ~450, DNote ~380, DContainer ~260, DCodeServer ~150, Metrics/Greeting widgets ~170. Package repos and READMEs are the authority for each: `plugins/{Name}/README.md`, `plugins/{Name}/docs/`.

## Laravel features in use

These are what the Rust side must replace. Counts cover core + installed packages, tests excluded.

| Feature | Count | Notes |
|---|---:|---|
| HTTP routes | 582 | Largest areas: DSpec 99, DWebEnv 91, DProject 84, DCode 69, `api/p2p` 30, DVault 26, `api/agent-mesh` 23 |
| Controllers | 123 | Thin by rule; logic lives in services |
| Request validation (`validate`/`rules`) | 194 | Error shape is the `ApiMessage` contract (below) |
| Eloquent models | 78 | Core 20, DProject 18, DWebEnv 8, DCode 8, DVault/DMarket/DCalendar 5 each |
| Query builder / Eloquent calls | ~1,800 | The bulk of the porting work |
| Migrations | 188 | Core 56, DProject 44, DCode 30, DWebEnv 20, DSpec 12; schema reference: `docs/00-reference/20-database.md` |
| Artisan commands | 51 | Core 32, DMarket 9, DProject 4, DSpec 3; several are run by `drunnerd` schedules |
| MCP tools (`laravel/mcp`) | 91 | DWebEnv 45, core 25, DSpec 6, DCode 4, AiChat 4, DSystem 3; endpoint `POST /mcp/dlabs`, bearer `AICHAT_MCP_TOKEN` |
| Events + listeners | ~61 | Includes P2P mailbox listeners and core events (`CertRevoked`, `AuthorityEventStored`, `PluginChanged`, `WindowLayoutUpdated`) |
| Queued jobs | 5 | Database queue driver |
| Broadcasting | 5 | Laravel Reverb, Pusher protocol, consumed by `laravel-echo` + `pusher-js` |
| Shell execution (`Process`) | ~109 | git (DCode, core, DProject), launchctl/sudo/ps/tail (DWebEnv), docker CLI (DContainer), supervisorctl (core) |
| Outbound HTTP (`Http`) | ~60 | Mostly to `p2pd` on `127.0.0.1:3040` and other daemons |
| Translations `__()` | ~189 | Backend catalogs: 52 PHP files under `lang/` and package `lang/` |
| Crypto (`sodium_*`, `openssl_*`) | ~55 | Licensing, KeyVault, DVault, DSpec |

Composer dependencies: `laravel/framework`, `laravel/mcp`, `laravel/octane`, `laravel/reverb`, `laravel/tinker`, `nikic/php-parser`, `predis/predis`, `rlanvin/php-rrule`, `symfony/yaml`, `neuron-core/neuron-ai` (no direct use found).

## Contracts the new system must keep

The UI must keep working unchanged through the migration, so these are fixed points:

- **Origin.** The workspace is served at `http://localhost:5758` / `http://127.0.0.1:5758`. Daemons (`p2pd`, metrics, terminal, code-server) allowlist that origin; keep the port.
- **Kernel HTTP API.** Relative `fetch('/api/...')` from the kernel and `ctx.apiBase` (`/api/plugins/{slug}`) from packages: 121 `fetch(` call sites and ~410 `apiBase` uses. Paths, methods, status codes, and JSON shapes stay byte-compatible.
- **Origin guard.** `VerifyBrowserOrigin` (`browser.origin` middleware): accepts `Sec-Fetch-Site: same-origin|none`, otherwise compares `Origin`, and requires a preflight-only marker (`X-Requested-With`, `X-DLabsOS-Request`, or a JSON content type) on mutating requests without `Origin`. Error keys `http.cross_site_rejected`, `http.request_marker_required`.
- **Error shape.** `ApiMessage`: `{ "message", "key", "params" }`, keys `ns::path` for packages; the UI re-translates via `kernel/lib/apiError.js`.
- **Boot payload.** `window.__DLABS_BOOT__` from `DesktopController` (onboarding, lock, locale, display name, Reverb host/port/key). The HTML shell is `resources/views/workspace/index.blade.php`.
- **Plugin context.** `ctx` keys passed by `Window.svelte`: `apiBase args assistant canOpenIntent i license openIntent openWindow p t theme ui window windowId`. Contract: `docs/00-reference/50-workspace/10-plugins.md`, `00-desktop-kernel.md`.
- **Realtime.** Pusher protocol over WebSocket (Reverb, `127.0.0.1:8081`) with keys from `.env`; channel auth at `/broadcasting/auth`.
- **Direct daemon APIs used by the browser.** `p2pd` HTTP + SSE on `3040` (`docs/00-reference/50-workspace/70-p2p/10-transport-api.md`), metrics SSE on `3030`, terminal WebSocket on `3031`, code-server on `3050`.
- **Package manifest.** Fields in use: `slug name version description compat backend width height icon category i18n protected surfaces apiBase kind provision daemon daemons`; daemon block fields `build cwd env health name port program ready requires runtime schedule stop_timeout type windows` (`docs/00-reference/35-process-runner.md`).
- **MCP.** `POST /mcp/dlabs` (bearer token) and package MCP servers; tool names are stable API for AI clients.

## Runtime daemons and ports

| Unit | Owner | Runtime | Port | Notes |
|---|---|---|---:|---|
| `p2p` | core | Rust | 3040 | iroh endpoint, contacts, mailbox, doc, feed, blobs, signal |
| `drunner` | core | Go | 3034 | launchd/systemd/Task Scheduler starts it; supervises all units |
| `metricsd` | Metrics widget | Go | 3030 | SSE + SQLite ring buffer |
| `termd` | DCode | Go | 3031 | PTY over WebSocket, optional tmux |
| `dcode-agent`, `dcode-audit` | DCode | Python | - | Claude Agent SDK workers |
| `aichatd` | AiChat widget | Python (FastAPI) | 3037 | Claude Agent SDK sessions |
| `code-server` | DCodeServer | Node (standalone) | 3050 | Third-party; stays external |
| oneshot schedules | DProject, DSpec, core (`core-self-update`) | `php artisan ...` | - | Cron/interval units |

## Data and secrets to migrate

- **`database/database.sqlite`.** All core and package tables; ownership per table in `docs/00-reference/20-database.md`.
- **`.env` secrets.** `APP_KEY` (decrypts Laravel-encrypted data, so it must be imported), `REVERB_APP_*`, `AICHAT_MCP_TOKEN`, `P2P_*` (presence, TURN), Unsplash key.
- **Laravel-encrypted values (AES-256-CBC + HMAC with `APP_KEY`).** Cast `encrypted` on core `projects.db_password` and DWebEnv `db_password`, DSpec `key_encrypted`; `encrypted:array` on DChat `keys`. Direct `Crypt::` calls exist in DSpec (12), DVault (6), and core (5), some of which may use PHP `serialize`. The importer must decrypt all of them (see [30-migration-strategy](30-migration-strategy.md#laravel-encrypted-data)).
- **P2P state** under `storage/daemons/p2p/`: `identity.key`, `enc.key`, `contacts.automerge`, `docs/`, `feed/`, `mailbox*/`, `custody/`, `liveness.json`, `config.json`.
- **Key custody.** KeyVault envelopes (`docs/00-reference/60-licensing/11-key-protection.md`) and DVault master envelope under `storage/dvault/`.
- **Package files** under `storage/app/` (for example `dnote`, `dspec`, `dcode`), the metrics SQLite, code-server user data, and AI chat memory.

Paths are listed in `docs/00-reference/30-runtime-paths.md`; the importer reads that doc as its checklist.

## Toolchain on the development node

rustc/cargo 1.93.1, Go 1.27.4, Node 24.22, Svelte 5.56, Vite 8, PHP 8.5 (CLI). `p2pd` uses iroh 1.0.3, iroh-gossip 0.101, Automerge 0.5, axum 0.8, tokio 1.53 and is a binary-only crate today.

## Re-measuring

```bash
# lines per area (non-blank), excluding vendor/node_modules/build output
find app routes config bootstrap database -name '*.php' | xargs cat | grep -cv '^\s*$'
for p in plugins/* widgets/*; do echo "$p $(find $p -name '*.php' -not -path '*/Tests/*' | xargs cat 2>/dev/null | grep -cv '^\s*$')"; done
# routes per area
php artisan route:list --json | jq -r '.[].uri' | awk -F/ '{print ($2=="plugins")?$3:$1"/"$2}' | sort | uniq -c | sort -rn
# MCP tools, models, migrations, commands
rg --no-ignore -l -g '*.php' 'extends Tool\b' app plugins widgets | wc -l
rg --no-ignore -l -g '*.php' -g '!**/Tests/**' 'extends Model\b' app plugins widgets | wc -l
find database plugins widgets -path '*migrations/*.php' | wc -l
rg --no-ignore -l -g '*.php' 'extends Command\b' app plugins widgets | wc -l
```
