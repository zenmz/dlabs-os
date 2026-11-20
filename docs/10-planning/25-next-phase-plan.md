# Next-phase plan

Remaining platform work after Phase 1 stabilization: one open item (live Windows bundle validation) plus the strategic roadmap. Read before planning core release or multi-OS work.

## State

- Kernel 1.5.0; 1,074 tests green.
- `/api/widget-layout` and `/api/unsplash/track-download` no longer hit HTTP 419 on non-trustworthy origins (LAN IP, `http://server.test:5758`).
- `:where(button)` inline `nowrap` baseline and `wrap` prop of `@dlabsos/ui` are documented and in the DKit catalog.
- All 24 sub-repos under `plugins/` and `widgets/` have a clean working tree.

## Done

| Item | Outcome |
|---|---|
| GET routes must be side-effect free (browsers pass cross-site navigation/`<img>` without an `Origin` header) | `LicensingController::status` is read-only; daily snapshot via `POST /api/licenses/snapshot` and server-side boot in `DesktopController::index`. Package GET routes with side effects (read-state marking, git update checks, paid AI calls) are coordinated in those packages. |
| Presence transport | Production uses the self-hosted Redis KV endpoint (`dietnyaman.co.id:8084`); `daemons/p2p/presence-worker/` (Cloudflare Worker) stays as an alternative option. |
| `licensing.core_gate` | Trial (30 days), restricted shell, and clock-rollback mitigation proven in `CoreGateEnforcementSimulationTest`; `php artisan license:gate-check` reports arming readiness. Default stays `false` for developer/personal workspaces; set `LICENSING_CORE_GATE=true` in `.env` for numbered release distributions. |
| Windows Claude Code integration branch | `origin/fix/windows-claude-code-integration` (commit `d3b5bfe5`) is fully in `main`. |

## Open

### Windows native bundle validation
`php artisan core:bundle --target=windows-amd64` produces a full archive (FrankenPHP, RoadRunner/Octane, `node.exe`, `.cmd` shims, `drunnerd`) but is unverified on native Windows. On a real VM/machine:
1. Validate `install.ps1` and `.env` initialization.
2. Confirm `rr.exe` / FrankenPHP serve requests through `/up`.
3. Confirm daemon registration in Task Scheduler via `drunnerd`.
Also pending: evaluate Python `aichatd` dependency vs a standalone binary.

## Strategic roadmap

1. **Unified MCP manager** - `laravel/mcp` is installed in core; provide MCP server and client management so core hosts tools for desktop AI agents (Claude Code, Antigravity, local LLMs).
2. **Generic P2P mesh fabric** - see [`30-p2p-mesh-fabric.md`](30-p2p-mesh-fabric.md): human vs agent identity and provenance audit trail over Automerge CRDT.
3. **Task & calendar workspace module** - personal/small-team task tracker inside the desktop workspace.
