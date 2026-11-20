# Database Schema

Schema of the app's internal SQLite DB (`database/database.sqlite`): core tables and who owns the rest. Migrations + models are the source of truth; if this doc conflicts, they win.

## Migration locations

Migrations live in FOUR places, all applied to the same SQLite file. Table `migrations` is global, so file-name order across folders still matters.

| Location | Owner | Loaded by |
|---|---|---|
| `database/migrations/` | core (incl. `app/Licensing/` and `app/Commerce/`) | Laravel default |
| `plugins/{Nama}/database/migrations/` | plugin | `{Nama}ServiceProvider::boot()` |
| `widgets/{Nama}/database/migrations/` | widget | widget provider |
| `plugins/DMarketIssuance/database/migrations/` | headless issuer-side package: `license_approval_journal` | `DMarketIssuanceServiceProvider` |

This doc maps CORE tables only, column by column. Plugin/widget tables live in their package docs (package knowledge ships with the package), e.g. `workspaces`, `project_processes`, and all `dwebenv_*` in [`plugins/DWebEnv/docs/10-skema-data.md`](../../plugins/DWebEnv/docs/10-skema-data.md). Do not enumerate plugin tables here.

**How packages attach to core tables.** Plugin tables hang off `projects` via FK `project_id`. Relations from the core model side are NOT written in `App\Models\Project`; packages register them with `Project::resolveRelationUsing()` in their provider. So `projects` has no FK to any plugin table, including the workspace association, which lives in DWebEnv's link table `dwebenv_workspace_project`, not a `projects.workspace_id` column.

## Tables

`projects` is shared: core-owned, used by DWebEnv and DCode (`dcode_tasks.project_id`). Rows are created **lazily**, when the first work arrives for a repo (via `App\Contracts\CodeWorkbench`, see [`00-architecture.md`](00-architecture.md#code-workbench-and-project-tracker)). `users` and `settings` stand alone; auth is inactive.


### `projects`

Flat core entity; no project-to-project hierarchy. Domain, workspace association, and Supervisor processes are DWebEnv-owned tables hanging off `project_id` ([schema doc](../../plugins/DWebEnv/docs/10-skema-data.md)), keeping core `projects` free of plugin tables.

| Column | Type | Null | Index | Cast | Notes |
|---|---|---|---|---|---|
| `id` | bigint | no | PK | — | |
| `name` | string | no | — | — | Free-format display label (spaces/symbols allowed). NOT unique; uniqueness is `slug`'s job. |
| `slug` | string | no | UNIQUE | — | Used for project folder name and `.test` subdomain (not `name`), so renaming the title never moves folder/vhost. Collision → suffix `-2`/`-3` (`Project::makeUniqueSlug()`). |
| `description` | text | yes | — | — | Used by plugin DWebEnv. |
| `types` | json | yes | — | `array` | Project type tags (e.g. `laravel`, `node`) for filtering/display. |
| `icon_path` | string | yes | — | — | Project icon path (disk `public`), accessor `icon_url`. |
| `hero_image_path` | string | yes | — | — | Project hero image path (disk `public`), accessor `hero_image_url`. |
| `path` | string | yes | — | — | Absolute filesystem path. Filled on create (`ProjectDomainService::provisionNewProject()`: mkdir + `git init`; does NOT auto-provision `public/`/nginx/hosts). One folder is served by ALL domains of the project (root and nested subdomains) unless overridden per domain via `dwebenv_project_domains.document_root`. |
| `php_version` | string | no | — | — | Default `8.5`. Changing it (`ProjectService::updatePhpVersion()`) applies to ALL domains of the project (loops `$project->domains`). |
| `db_engine` | string | no | — | — | Default `mariadb`, or `pgsql` |
| `db_host`, `db_port`, `db_name`, `db_user` | string/int | yes | — | — | |
| `db_password` | string | yes | — | `encrypted` + `$hidden` | Decrypted with the Laravel app key; never plaintext in JSON responses. NEVER written to DWebEnv's per-project `.dlabs/*.yml` (see the DWebEnv schema doc). |
| `redis_enabled` | bool | no | — | `boolean` | Default `false` |
| `redis_prefix` | string | yes | — | — | Accessor `redisPrefix()` appends `:` |
| `created_at`, `updated_at` | timestamp | — | — | — | |

**Model helpers** (`app/Models/Project.php`): `hasDatabase()`, `hasRedis()`, `redisPrefix()`, `getDomainUrlAttribute()`, `getDbEngineLabelAttribute()`. The model declares no relation to plugin tables: `domains()`, `rootDomain()`, `workspaces()`, `processes()` are registered by DWebEnv via `Project::resolveRelationUsing()`. Accessor `getDomainAttribute()` (in `$appends`) answers through `App\Contracts\ProjectDomainResolver`, implemented by DWebEnv; without that plugin it returns `null`. A project can have several root domains, so new code reads `project.domains` (array from the detail endpoint), not this single accessor.

### `settings`

Global KV store (AI and dashboard preferences). Columns: `id` bigint PK, `key` string UNIQUE, `value` json nullable (cast `array`), timestamps.

### `users`

Default Laravel auth schema. **Unused** (no login). Columns: `id`, `name`, `email` (UNIQUE), `email_verified_at`, `password` (hashed), `remember_token`, timestamps. Framework tables from default Laravel migrations (leave alone): `password_reset_tokens`, `sessions`, `cache`, `cache_locks`, `jobs`, `job_batches`, `failed_jobs`.

## Core tables: agent mesh

`agent_rosters`, `agent_audit_log`, `agent_contact_overrides`, `agent_private_projects`, `agent_outbound`, `agent_peer_cards`, `agent_inbound`, `agent_approvals`, `agent_threads`, `agent_thread_turns`, `agent_repo_bindings`, `agent_task_inbox`, `agent_task_outbox`, `agent_local_calls`, `agent_scoped_tokens` (`app/AgentMesh/`, on every node). Contract and keys: [`50-workspace/70-p2p/70-agent-mesh.md`](50-workspace/70-p2p/70-agent-mesh.md). `p2p_mailbox_dead_letters` holds mailbox items `p2p:listen` parked after repeated handler failures (payload at most 64 KB, rows deleted after 30 days) ([`50-workspace/70-p2p/40-mailbox.md`](50-workspace/70-p2p/40-mailbox.md)).

## Core tables: license & commerce

Ownership is split over four layers, which decides what exists on which node:

| Layer | Tables | Where |
|---|---|---|
| Core (`database/migrations/`) | `license_*` (gate, `app/Licensing/`), `dmarket_orders` (order substrate, `app/Commerce/`) | EVERY node |
| Package `DMarket` | `dmarket_catalog_*`, `dmarket_package_*`, `license_bundle_vault` | every node (protected App Store), package-owned |
| Package `DMarketGoods` | `dmarket_listings`, `dmarket_merchant_follows`, `dmarket_search_*`, `dmarket_trade_receipts`, `dmarket_order_contacts` | only nodes that install it |
| Package `DMarketIssuance` | `license_approval_journal` | issuer machine only |

Operational plugins (`DMarketCatalog`, `DMarketOrderApproval`, …) are only the UI face on top.

Columns are not copied here. Field semantics (why `verify_status`, what `missing_refs` means, fork handling) are in [`60-licensing/`](60-licensing/README.md); canonical forms in `app/Licensing/`. This doc keeps **which tables exist and their role**.

### License chain (ingest & verify; on ALL nodes)

| Table | Role | Key |
|---|---|---|
| `license_issuer_events` | Issue/renew/revoke/migrate events from issuers, per-issuer with `sequence` + `prev_event_hash` | `event_hash` PK |
| `license_authority_events` | Authority events (cert issue/revoke, root policy) with `root_epoch` + `root_signatures` | `event_hash` PK |
| `license_checkpoints` | Periodic signed summary (`authority_heads`/`issuer_heads`/`merkle_root_of_events`) | `id` |
| `license_entitlement_cache` | **Derived**, not source of truth: event fold → allow/deny per `(license_id, product_id, node_pubkey)` | `license_id` |
| `license_bundle_vault` | `LicensePayload` per `license_commitment`, used to walk the chain on renew/migrate. **Owned by `DMarket`**: the buyer stores the private payload | `license_commitment` |
| `license_approval_journal` | Write-ahead idempotency journal for approvals (`unsigned_payload` → `collected_signatures` → `event_hash`). **Owned by `DMarketIssuance`** | `request_id` |
| `license_trials` | Local trial per `(product_id, node_pubkey)`; `mac` binds a clock high-water mark so DB copy / clock rollback is detected, fail-closed | `product_id` |
| `license_gate_snapshots` | One row per day: core-gate decision in observe mode (`would_block_slugs`, `clock_suspicious`, `stale`/`forked`). Written at desktop boot, not by a scheduler | `observed_on` |

`status` + `missing_refs` in the two event tables = **quarantine**: objects whose parent has not arrived are stored as-is and reprocessed, not dropped.

### Catalog, release, order (commerce)

| Table | Role |
|---|---|
| `dmarket_catalog_products` | Product definition signed by the catalog issuer |
| `dmarket_catalog_offers` | Seller offer on a product (price, terms, signer↔endpoint binding) |
| `dmarket_orders` | One row per order, `role` buyer/seller; each protocol phase stored whole as signed JSON (`request_json`…`approved_json`). **Core** (`app/Commerce/`): used by both verticals, so it must not follow either package |
| `dmarket_order_contacts` | Shipping address for physical goods; has `purge_after`, deliberately ephemeral |
| `dmarket_package_releases` / `dmarket_package_withdrawals` | Release artifact signed by the release signer + its withdrawal |
| `dmarket_trade_receipts` | Witnessed transaction proof (rating, countersignature); reputation input |
| `dmarket_listings` / `dmarket_merchant_follows` | Peer-to-peer physical goods storefront + followed sellers |
| `dmarket_search_queries` / `dmarket_search_results` | Search spread across peers (`ttl`, `hop`, `expires_at`); answer cache, not a permanent index |

`content_hash` PKs: objects are **content-addressed**, so re-ingest from any peer is idempotent. Core migration order: `ls database/migrations/`.

## Notes

- **Encrypted cast** (`db_password`) uses the Laravel app key. If `APP_KEY` in `.env` is lost or changed, project passwords cannot be decrypted; reset via route `projects.database.reset`.
- **JSON cast** (`types`, `settings.value`) always serializes a PHP array. Never write a raw JSON string through the model.
- **SQLite** is a single file. Backup = copy `database/database.sqlite`.
- **`doctrine/dbal`** is a dependency (`composer.json`): required for `Schema::table()->column()->change()` in any migration that alters an existing column (nullable, type, …).
