# Database Architecture

Schema layout and SQLite storage mechanics for DLabsOS 1.0.

## Database Engine

- **Engine:** SQLite 3 via `sqlx` (Rust native).
- **Driver:** Pure Rust `sqlx-sqlite` with WAL (`Write-Ahead Logging`) enabled.
- **Pragmas:**
  - `PRAGMA journal_mode = WAL;`
  - `PRAGMA synchronous = NORMAL;`
  - `PRAGMA foreign_keys = ON;`
  - `PRAGMA busy_timeout = 5000;`

## Database Files

1. **Core Database (`core.sqlite` / `database.sqlite`):**
   - Stores only core system tables: settings, preferences, workspace activities, background jobs, licensing records, P2P contacts, and trust roots.
   - Initialized via baseline migration `0001_baseline.sql` in `crates/dlabs-db/migrations/`.
   - Migration state tracked in `_dlabs_migrations`.

2. **Per-Package Databases (`plugins/{slug}/database.sqlite`):**
   - Each package owns an independent SQLite file within its package directory.
   - Migrations are defined and managed within the package guest component.
   - Clean uninstall requires only deleting the package directory without orphan rows in core.

## Baseline Schema Summary

Core tables managed by `dlabs-db`:
- `settings`: Key-value application configuration and state.
- `desktop_icons`, `dock_orders`, `sidebar_widths`, `widget_layouts`, `window_layouts`: Workspace preferences.
- `licenses`, `license_events`, `product_entitlements`: Licensing trust state.
- `jobs`, `failed_jobs`: SQLite queue and async worker state.
- `workspace_activities`: Audit log and system events.
- `p2p_contacts`, `p2p_mailbox_inbox`, `p2p_mailbox_outbox`: Local node communication state.
