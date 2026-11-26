# Workspace & Plugin System — Index

Architecture of the personal workspace: a Svelte desktop in the browser hosting plugins and widgets. Start here to find the right doc and the core routes.

| Doc | Covers |
|---|---|
| [`00-desktop-kernel.md`](00-desktop-kernel.md) | window manager, theme, `ctx.window`, `ctx.ui`, card registry, boot payload, CSRF/logging |
| [`01-dock-launchpad-icons.md`](01-dock-launchpad-icons.md) | dock, desktop icons, Launchpad |
| [`05-sdk.md`](05-sdk.md) | package SDK: public API, `ctx`, capabilities, versioning, `/api/sdk/v1` |
| [`10-plugins.md`](10-plugins.md) | plugin packages, mount contract, routes, pack/install |
| [`20-widgets.md`](20-widgets.md) · [`21-package-daemons.md`](21-package-daemons.md) | widget surfaces and grid · package daemons, `daemon:sync` |
| [`30-design-system.md`](30-design-system.md) · [`31-ui-components.md`](31-ui-components.md) · [`32-code-editor.md`](32-code-editor.md) · [`33-diagram.md`](33-diagram.md) | `@dlabsos/ui` rules, components, CodeEditor, diagrams |
| [`40-skins.md`](40-skins.md) | runtime skins |
| [`45-notifications.md`](45-notifications.md) | notifications: `ctx.notify`, kernel host, prefs/DND, boot hooks |
| [`50-mcp-tools.md`](50-mcp-tools.md) | Laravel as MCP server |
| [`60-lock-onboarding.md`](60-lock-onboarding.md) | PIN lock, Welcome Wizard |
| [`70-p2p/`](70-p2p/README.md) | P2P layer |
| [`80-svelte-legacy-reactivity.md`](80-svelte-legacy-reactivity.md) | runes stores in legacy components |
| [`90-i18n.md`](90-i18n.md) | i18n |

## Architecture rules

- **One UI:** the Svelte workspace at `/`; no Blade/Alpine, no separate admin pages (web-env UI is plugin DWebEnv). One cohesive desktop for all system control.
- **Svelte** for desktop and plugins: compiles to vanilla JS, small bundles, low memory for an always-on UI.
- **Island architecture, not Inertia/SPA:** each plugin mounts/unmounts into a window independent of server routing.
- **Self-contained packages**, one folder per plugin/widget ([`10-plugins.md`](10-plugins.md)).
- `/` starts with no open window; windows open from the dock.

## Core routes

Every `/api/*` route carries `browser.origin` except daemon/agent routes with token middleware ([`10-plugins.md`](10-plugins.md#browser-routes-must-use-the-origin-guard)).

| Route | Purpose |
|---|---|
| `GET /` | desktop page (`resources/views/workspace/index.blade.php`, `<body class="desktop-body">`), route name `workspace` |
| `GET /workspace` | 301 → `/` (old bookmarks) |
| `GET /api/plugins` | installed plugins (`PluginManager::all()`) |
| `/api/lock/*`, `POST /api/onboarding/complete` | [`60-lock-onboarding.md`](60-lock-onboarding.md) |
| `/api/themes`, `/api/themes/{slug}/css`, `/api/desktop-preferences/skin` | [`40-skins.md`](40-skins.md) |
| `POST /api/ai-chat/*` | ai-chat widget (list in its `routes.php`), CSRF-exempt in `bootstrap/app.php` |
| `POST /mcp/dlabs` | MCP server, bearer `AICHAT_MCP_TOKEN` ([`50-mcp-tools.md`](50-mcp-tools.md)) |
| `/api/plugins/{slug}/*` | plugin-owned (service provider), wrapped in `browser.origin` + `SubstituteBindings`; see `plugins/{Name}/README.md` |

Plugin daemons (PTY, LAN scanner, …) are reached by the browser directly (WebSocket/SSE on `127.0.0.1`), not through Laravel.
