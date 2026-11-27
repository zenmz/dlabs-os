# Feature Map

Where each core feature lives: route → controller → service → runtime artifact. Domain features belong to standalone packages.

## Web environment (DWebEnv)

Plugin **DWebEnv** (routes `api/plugins/dwebenv/*`) is the only web-env UI: Projects, Nginx, Supervisor, PHP-FPM, Database, Redis, Hosts, with its own controllers, models (incl. `Workspace`), migrations, services. Core has zero dependency on it (`App\Contracts\ProjectDomainResolver`). Breakdown: [`plugins/DWebEnv/README.md`](../../plugins/DWebEnv/README.md); DB: [`20-database.md`](20-database.md). AI Chat is widget AiChat (`widgets/AiChat/README.md`); core provides `AiConfigService` and `AiOneShotService`.

## Daemons

- **`metricsd`**: widget Metrics (`widgets/Metrics/README.md`), Go, streams to the browser via SSE ([daemon](../../widgets/Metrics/daemon/metrics/README.md)).
- **`aichatd`**: widget AiChat, Python, reached privately by Laravel via Unix socket (POSIX) / loopback TCP (Windows) ([daemon](../../widgets/AiChat/daemon/ai-chat/README.md)).
- **OS notifications have no daemon**: `crates/dlabs-http/src/os_notify.rs` shows the native banner and plays the call ringtone in-process, when no workspace page has focus ([`50-workspace/45-notifications.md`](50-workspace/45-notifications.md)).

## P2P kernel (`p2pd`)

Core-owned Rust daemon `daemons/p2p/` (`kind:"core"`), always on, not uninstallable. Four generic pipes (mailbox/topic/doc/feed) + contact directory, **domain-blind**; plugin semantics (chat, orders, wallet) never enter the kernel.

| Item | Location |
|---|---|
| Daemon | `daemons/p2p/src/` (`p2pd`, `127.0.0.1:3040`) |
| Frontend SDK | `resources/js/kernel/p2p/` → `ctx.p2p` (`mailbox`/`topic`/`doc`/`feed`) |
| Backend | `app/Services/P2pService.php` + `app/Console/Commands/P2pListen.php` |
| Browser bridge | `Workspace\P2pController` |
| Contract | [`50-workspace/70-p2p/`](50-workspace/70-p2p/README.md) |

## License & commerce (core)

| Item | Location |
|---|---|
| License gate & entitlements | `app/Licensing/` + `app/KeyVault/` (all nodes), [`60-licensing/`](60-licensing/README.md) |
| Order substrate | `app/Commerce/` (all nodes) |
| App Store | `plugins/DMarket/` (protected, ships with core) |
| Physical goods | `plugins/DMarketGoods/` |
| Issuer side | `plugins/DMarketIssuance/` (**headless**, issuer machines only) |
| API | `GET /api/licenses/*`, `POST /api/licenses/decision/{product_id}/require` (`Workspace\LicensingController`) |
| Frontend gate | `resources/js/kernel/license/` (`client.js` → `ctx.license`, `restrictedShell.js`) + `kernel/desktop/LicenseGate.svelte` (mounted by `Window.svelte::gateOrNull`) |
| Tables | `license_*`, `dmarket_*` ([`20-database.md`](20-database.md#core-tables-license--commerce)) |

Operational plugins (`DMarketCatalog`, `DMarketOrderApproval`, …) are UI faces, don't ship with core, and removing them deletes no license/order data.

## Workspace & plugins

| Item | Location |
|---|---|
| Desktop route | `GET /` → `Workspace\DesktopController@index` (name `workspace`); `GET /workspace` 301 → `/` |
| View | `resources/views/workspace/index.blade.php` (`<body class="desktop-body">`) |
| Frontend | `resources/js/kernel/`: `desktop/` (`Desktop`/`Window`/`windowStore`/`pluginLoader`/`Background`/dialog/theme + `widgetLoader`/`WidgetHost`/`widgetContext`), `components/`, `lib/`, `license/`, `p2p/`. Features are packages in `{widgets,plugins}/{Nama}/frontend/*`; the kernel never hard-imports them |
| Dock / background | Vertical left dock of glass squircles; `kernel/Background.svelte` blurred gradient blobs scoped by `desktop-body` in `app.css` |
| Plugin list | `GET /api/plugins` → `Workspace\PluginController@index`; `app/Support/PluginManager.php` scans `plugins/*/manifest.json` ([`50-workspace/10-plugins.md`](50-workspace/10-plugins.md)) |
| Widgets | Scan `widgets/{Nama}/frontend/*/manifest.json` + optional backend; System Monitor is a `kind:'window'` widget surface ([`50-workspace/20-widgets.md`](50-workspace/20-widgets.md)) |
| Pack/install/uninstall | `plugin:*` / `widget:*`, logic in `app/Support/PluginPackager.php` (uninstall deletes files only; `--purge` drops tables) |

Architecture: [`50-workspace/README.md`](50-workspace/README.md).
