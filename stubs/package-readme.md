# {Plugin|Widget}: {Name} (`{slug}`)

{One or two sentences: what this package does for the user.} This README is the **package
document** (it ships with `{plugin|widget}:pack` and stands alone when shared). For *how the
{plugin|widget} system works in general* (mount/unmount or mountSurface contract, `ctx`,
pack/install lifecycle) see the platform contract:
[`docs/00-reference/50-workspace/{10-plugins|20-widgets}.md`](../../docs/00-reference/50-workspace/10-plugins.md). **Do not duplicate it here.**

> Core docs do NOT enumerate concrete packages: the catalog is the filesystem manifests plus
> each package README. All package detail lives here.

## Package map

| Folder | Contents |
|---|---|
| package root | Flat Laravel backend + `manifest.json` (+ `{Name}ServiceProvider` if there is a backend) |
| `frontend/` | Svelte frontend (`mount`/`unmount` or `mountSurface`/`unmountSurface` contract) |
| `Tests/` (optional) | Package PHP tests, run by the host via `composer test` |
| `{package}/daemon/{daemonSlug}/` (optional) | Daemon source when the manifest has a `"daemon"` block |

## Backend

{Summarize ServiceProvider, routes, controllers, models, migrations, services. Remove this
section for frontend-only packages.}

## Frontend

{Summarize the `main.js` entry and main components.}

## MCP tools (optional)

{Tools this package contributes + type (READ/ACTION/DESTRUCTIVE) + guardrails. Remove if it
contributes none. General contract: `docs/00-reference/50-workspace/50-mcp-tools.md`.}

## Dependency boundary

{Dependencies on the core (reasonable and one-way). The core has zero dependency back on the
package; state the acid test: delete the package folder and the core still boots.}

## See also

- Platform contract: [`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md) / [`20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md)
