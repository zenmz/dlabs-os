# Database Schema

Skema DB internal app (SQLite di `database/database.sqlite`). Sumber kebenaran: file migration + model. Kalau ada konflik dengan dokumen ini, file migration/model menang.

**Migration hidup di EMPAT tempat** (semuanya masuk satu file SQLite yang sama — `migrations` tabelnya global, jadi urutan nama file lintas-folder tetap berarti):

| Lokasi | Pemilik | Di-load oleh |
|---|---|---|
| `database/migrations/` | inti (termasuk `app/Licensing/` dan `app/Commerce/`) | Laravel default |
| `plugins/{Nama}/database/migrations/` | plugin | `{Nama}ServiceProvider::boot()` |
| `widgets/{Nama}/database/migrations/` | widget | provider widget |
| `plugins/DMarketIssuance/database/migrations/` | paket headless sisi penerbit: `license_approval_journal` | `DMarketIssuanceServiceProvider` |

**Dokumen ini memetakan tabel INTI + DWebEnv secara kolom-per-kolom.** Tabel milik plugin/widget lain (`dproject_*`, `dcode_*`, `dchitchat_*`, `dmarket_ops_*`, `ai_chat_*`) **sengaja tidak disalin ke sini** — sama alasannya dengan larangan enumerasi plugin di [`00-naming-convention.md`](../00-naming-convention.md): daftar manual cepat basi. Skemanya ada di migration paket masing-masing + README paket.

`workspaces` bisa **berhierarki** (kolom `parent_id` self-referencing, nullable, `nullOnDelete`) — unlimited depth, anti-siklus divalidasi di `WorkspaceController::update()` lewat `Workspace::descendantIds()`. Model & migration `workspaces` milik **plugin DWebEnv** (`plugins/DWebEnv/database/migrations/`, model `App\Plugins\DWebEnv\Models\Workspace`) — bukan core, meski nama file migration tetap ikut urutan global. Asosiasi workspace↔project hidup di tabel link `dwebenv_workspace_project`, bukan kolom di `projects` — supaya core tidak memegang FK ke tabel milik plugin. Kolom lama `projects.domain`/`document_root`/`ssl_*`/`parent_id`/`label` dan `dwebenv_project_domains.is_primary` **tidak ada lagi**: domain sepenuhnya jadi tanggung jawab `dwebenv_project_domains` (kolom `parent_domain_id` self-referencing, boleh lintas-project dalam satu workspace), dan `projects` diratakan (tanpa hierarki project-ke-project). Semua FK DWebEnv yang tadinya tak ber-index (SQLite tak auto-index FK) kini punya index eksplisit. Rasional kenapa sebagian migration ini core dan sebagian plugin-scoped: [`50-workspace/README.md`](50-workspace/README.md).

---

## ERD

```mermaid
erDiagram
    WORKSPACES ||--o{ DWEBENV_WORKSPACE_PROJECT : "hasMany"
    PROJECTS ||--|| DWEBENV_WORKSPACE_PROJECT : "hasOne (project_id UNIQUE)"
    PROJECTS ||--o{ PROJECT_PROCESSES : "hasMany"
    PROJECTS ||--o{ DWEBENV_PROJECT_DOMAINS : "domains (project_id)"
    DWEBENV_PROJECT_DOMAINS ||--o{ DWEBENV_PROJECT_DOMAINS : "childDomains (parent_domain_id, boleh lintas-project)"
    PROJECTS ||--o{ DWEBENV_PROJECT_EDGES : "from_project_id"
    PROJECTS ||--o{ DWEBENV_PROJECT_EDGES : "to_project_id"
    WORKSPACES ||--o{ DWEBENV_PROJECT_POSITIONS : "hasMany"
    PROJECTS ||--o{ DWEBENV_PROJECT_POSITIONS : "hasOne per workspace"
    SETTINGS {
        string key UK
        json value
    }
    USERS {
        string email UK
        string password
    }

    WORKSPACES {
        bigint id PK
        string slug UK
        string name
        text description
    }

    DWEBENV_WORKSPACE_PROJECT {
        bigint id PK
        bigint workspace_id FK "→workspaces, CASCADE, index"
        bigint project_id FK "→projects, CASCADE, UNIQUE (1 workspace/project)"
    }

    PROJECTS {
        bigint id PK
        string name
        text description
        string path "nullable"
        string php_version
        string db_engine
        string db_host
        int db_port
        string db_name
        string db_user
        string db_password "encrypted"
        bool redis_enabled
        string redis_prefix
        string ai_provider
        string ai_model
        text ai_system_message
        json ai_mcp_endpoints
    }
    DWEBENV_PROJECT_DOMAINS {
        bigint id PK
        bigint project_id FK
        bigint parent_domain_id FK "nullable, self-ref, boleh project lain (1 workspace)"
        string domain UK
        string document_root "nullable"
        bool ssl_enabled
        string ssl_cert_path "nullable"
        string ssl_key_path "nullable"
    }
    PROJECT_PROCESSES {
        bigint id PK
        bigint project_id FK
        string name
        text command
        string directory
        json environment
        bool enabled
        bool autostart
        bool autorestart
        int priority
    }
    DWEBENV_PROJECT_EDGES {
        bigint id PK
        bigint from_project_id FK
        bigint to_project_id FK
        string kind "public_entrypoint|internal_api|proxy"
        string nginx_path "nullable"
        string target_url "nullable"
        uuid marker UK
    }
    DWEBENV_PROJECT_POSITIONS {
        bigint id PK
        bigint workspace_id FK
        bigint project_id FK
        float x
        float y
    }
```

`USERS` & `SETTINGS` standalone — tidak ada relasi yang dipakai. `USERS` adalah default Laravel tapi auth tidak aktif (single-user, localhost).

---

## Tabel

### `workspaces`

Level pengelompokan project, milik plugin **DWebEnv** (model `App\Plugins\DWebEnv\Models\Workspace`, migration di `plugins/DWebEnv/database/migrations/` — lihat [`50-workspace/10-plugins.md`](50-workspace/10-plugins.md#plugin-terpasang)). Jangan disamakan dengan "personal workspace" desktop di root `/`, itu konsep UI yang berbeda meski namanya mirip.

Workspace bisa **berhierarki** (parent/child, unlimited depth) lewat `parent_id` self-referencing — relasi `parent()`/`children()` di model, plus `descendantIds()` untuk validasi anti-siklus saat ganti parent (`WorkspaceController::update()`). Hierarki ini murni data pengelompokan; tampilan sidebar (`WorkspaceSwitcher.svelte`) tetap flat (child diurutkan tepat di bawah parent-nya, dipisah divider antar grup root), penjelajahannya lewat panel visual `WorkspaceTreePanel.svelte` (lihat `40-feature-map.md`).

| Kolom | Tipe | Nullable | Index | Catatan |
|---|---|---|---|---|
| `id` | bigint | no | PK | |
| `slug` | string | no | UNIQUE | |
| `parent_id` | bigint | yes | FK → `workspaces`, `nullOnDelete` | Self-referencing, unlimited depth. `null` = root workspace. |
| `name` | string | no | — | |
| `description` | text | yes | — | |
| `icon_path` | string | yes | — | Path ikon workspace (disk `public`), accessor `icon_url` |
| timestamps | — | — | — | |

Semua project existing dari sebelum fitur ini ada di-backfill ke 1 workspace `slug=default` (migration `2026_07_14_050306_backfill_default_workspace.php`).

### `projects`

Entitas inti, **flat** — tidak ada hierarki project-ke-project (kolom `parent_id`/`label` tidak ada, baik di model maupun fisik di DB). Domain sepenuhnya jadi tanggung jawab tabel [`dwebenv_project_domains`](#dwebenv_project_domains) — lihat catatan di bawah. **Asosiasi workspace** bukan kolom di sini: hidup di tabel link [`dwebenv_workspace_project`](#dwebenv_workspace_project) milik DWebEnv, supaya core `projects` 0-dependency ke tabel plugin `workspaces`.

| Kolom | Tipe | Nullable | Index | Cast | Catatan |
|---|---|---|---|---|---|
| `id` | bigint | no | PK | — | |
| `name` | string | no | — | — | label tampilan BEBAS format (boleh spasi/simbol, mis. "Website https://bht.id") — TIDAK unik, itu tanggung jawab `slug`. |
| `slug` | string | no | UNIQUE | — | dipakai untuk nama folder project & subdomain `.test` (bukan `name`) — decoupled biar rename judul tampilan tak memindah folder/vhost. Tabrakan slug → suffix `-2`/`-3` (`Project::makeUniqueSlug()`). |
| `description` | text | yes | — | — | Ditambahkan untuk plugin DWebEnv. |
| `types` | json | yes | — | `array` | Tag jenis project (mis. `laravel`, `node`) untuk filter/tampilan. |
| `icon_path` | string | yes | — | — | Path ikon project (disk `public`), accessor `icon_url`. |
| `hero_image_path` | string | yes | — | — | Path gambar hero project (disk `public`), accessor `hero_image_url`. |
| `path` | string | **yes** | — | — | absolut filesystem. Diisi otomatis saat create (`ProjectDomainService::provisionNewProject()`: mkdir + `git init`, TIDAK auto-provision `public/`/nginx/hosts). Satu folder diserve oleh SEMUA domain project ini (root maupun subdomain bertingkat), kecuali di-override per-domain lewat `dwebenv_project_domains.document_root`. |
| `php_version` | string | no | — | — | default `8.5`. Ganti versi (`ProjectService::updatePhpVersion()`) berlaku ke SEMUA domain project ini (loop `$project->domains`), bukan cuma satu. |
| `db_engine` | string | no | — | — | default `mariadb`, atau `pgsql` |
| `db_host` | string | yes | — | — | |
| `db_port` | int | yes | — | — | |
| `db_name` | string | yes | — | — | |
| `db_user` | string | yes | — | — | |
| `db_password` | string | yes | — | `encrypted` + `$hidden` | dekrip via Laravel app key, tidak pernah muncul plaintext di response JSON. TIDAK PERNAH ditulis ke `.dlabs/database.yml` (lihat catatan `.dlabs/*.yml` di bawah). |
| `redis_enabled` | bool | no | — | `boolean` | default `false` |
| `redis_prefix` | string | yes | — | — | accessor `redisPrefix()` menambah `:` di akhir |
| `ai_provider` | string | yes | — | — | mis. `claude`, `codex` |
| `ai_model` | string | yes | — | — | mis. `claude-opus-4-7` |
| `ai_system_message` | text | yes | — | — | |
| `ai_mcp_endpoints` | json | yes | — | `array` | list URL MCP |
| `created_at`, `updated_at` | timestamp | — | — | — | |
| ~~`parent_id`~~, ~~`label`~~, ~~`domain`~~, ~~`document_root`~~, ~~`ssl_enabled`~~, ~~`ssl_cert_path`~~, ~~`ssl_key_path`~~ | — | — | — | — | **Tidak ada** — baik di model maupun fisik di DB. Domain root/tambahan & data SSL/document-root semuanya jadi tanggung jawab `dwebenv_project_domains`. |
| ~~`workspace_id`~~ | — | — | — | — | **Tidak ada** — baik kolom maupun FK. Asosiasi workspace hidup di tabel link `dwebenv_workspace_project`. |

**Helper di model** (`app/Models/Project.php`): `hasDatabase()`, `hasRedis()`, `redisPrefix()`, `getDomainUrlAttribute()`, `getDbEngineLabelAttribute()`. Relations: `processes()` (HasMany, satu-satunya relasi core). Relasi `domains()`/`rootDomain()` dimiliki plugin DWebEnv (lihat komentar di `Project.php`). **Asosiasi workspace bukan relasi di core** — lewat tabel link `dwebenv_workspace_project`; resolve via `App\Plugins\DWebEnv\Models\DWebEnvWorkspaceProject` (`workspaceIdFor()`/`projectIdsFor()`/`assign()`) atau `Workspace::projects()` (BelongsToMany). `rootDomain()` = HasOne, `whereNull('parent_domain_id')->oldest('id')` — representasi "satu domain root" untuk backward-compat. Accessor `getDomainAttribute()` (dari `$appends`) mengembalikan `rootDomain?->domain` — dipertahankan supaya `$project->domain` tetap bisa dipakai READ-ONLY di kode lama (admin Blade: `dashboard.blade.php`, `health/index.blade.php`, `HealthService`, `DWebEnvNginxSyncService`) tanpa breaking, walau project sekarang bisa punya lebih dari satu domain root — kode BARU (`ProjectDetail.svelte`, `NginxManagerPanel.svelte`) harus pakai `project.domains` (array lengkap dari endpoint detail), bukan accessor tunggal ini.

### `dwebenv_workspace_project`

Plugin-scoped (`plugins/DWebEnv/database/migrations/`). Tabel **link workspace↔project** — menggantikan peran kolom `projects.workspace_id` (yang tidak ada) supaya core `projects` tak menyimpan FK ke tabel plugin `workspaces` (inti 0-dependency ke plugin di level skema). `project_id` UNIQUE → satu workspace per project. Model `App\Plugins\DWebEnv\Models\DWebEnvWorkspaceProject` (helper statis `workspaceIdFor()`/`projectIdsFor()`/`assign()`); `Workspace::projects()` (BelongsToMany) melewati tabel ini.

| Kolom | Tipe | Nullable | Index | Catatan |
|---|---|---|---|---|
| `id` | bigint | no | PK | |
| `workspace_id` | bigint | no | FK→workspaces, CASCADE; **INDEX** | |
| `project_id` | bigint | no | FK→projects, CASCADE; **UNIQUE** | UNIQUE = 1 workspace per project |
| timestamps | — | — | — | |

Enforcement "wajib punya workspace" ada di level validasi controller DWebEnv (bukan constraint DB — `project_id` UNIQUE hanya mencegah ganda, tidak memaksa keberadaan baris).

### `dwebenv_project_domains`

Plugin-scoped (`plugins/DWebEnv/database/migrations/`). **Satu-satunya source-of-truth domain** — termasuk domain yang dulu disebut "domain utama" (`projects.domain`, sekarang tidak ada), yang cukup jadi baris di sini dengan `parent_domain_id = null`. Satu project boleh punya lebih dari satu domain root sekaligus. Model `App\Plugins\DWebEnv\Models\DWebEnvProjectDomain`. Accessor `Project::getDomainAttribute()` inti membacanya lewat interface `App\Contracts\ProjectDomainResolver` (impl DWebEnv), bukan referensi langsung — supaya inti 0-dependency ke plugin.

| Kolom | Tipe | Nullable | Index | Cast | Catatan |
|---|---|---|---|---|---|
| `id` | bigint | no | PK | — | |
| `project_id` | bigint | no | FK→projects, CASCADE; **INDEX** | — | Folder default yang diserve domain ini (`projects.path`). |
| `parent_domain_id` | bigint | yes | FK→dwebenv_project_domains, `nullOnDelete`; **INDEX** | — | `null` = domain root. Boleh menunjuk ke domain milik **project lain**, asal berada di **workspace yang sama** (divalidasi di `ProjectService::provisionExtraDomain()`/`ProjectDetailController::addDomain()`, bukan constraint DB) — mis. project "BE" pasang `api.domain.id` sebagai child dari `domain.id` milik project "FE" lain, satu workspace. |
| `domain` | string | no | UNIQUE | — | mis. `api.myapp.test` atau domain root mandiri apapun (bebas TLD, tidak harus `*.test`) |
| `document_root` | string | yes | — | — | Override root nginx untuk domain ini; null = default `{project.path}/public`. |
| `ssl_enabled` | bool | no | — | `boolean` | Default `false`. HTTPS lokal via `mkcert` (`App\Services\MkcertService`), bukan Let's Encrypt (domain lokal tidak publik). |
| `ssl_cert_path` | string | yes | — | — | Path absolut ke file cert mkcert (`storage/nginx/certs/{domain}.pem`), null kalau SSL off. |
| `ssl_key_path` | string | yes | — | — | Path absolut ke private key mkcert (`storage/nginx/certs/{domain}-key.pem`), null kalau SSL off. |
| timestamps | — | — | — | — | |

Status domain root/child ditentukan murni oleh `parent_domain_id IS NULL` — tidak ada kolom `is_primary` terpisah.

**Relations** (model): `project()` (BelongsTo), `parentDomain()` (BelongsTo self), `childDomains()` (HasMany self), `isRoot()` (`parent_domain_id === null`).

**Hapus domain**: `DELETE .../projects/{project}/domains/{domain}` (`ProjectDetailController::removeDomain`) — anak-anak domain ini (`childDomains`, termasuk lintas-project) di-`UPDATE parent_domain_id = NULL` dulu (jadi root sendiri, TIDAK ikut terhapus — tiap domain sudah independen: 1 file `.conf` + 1 hosts entry sendiri), baru file nginx+hosts domain ini sendiri dibersihkan via `ProjectService::removeDomain()`, baru row-nya dihapus. `ProjectService::delete()` (dipanggil dari admin lama maupun plugin, satu-satunya jalur cleanup) melakukan hal sama untuk semua domain sebuah project sebelum project-nya dihapus.

**Endpoint tambah domain baru**: `POST .../projects/{project}/domains` (`ProjectDetailController::addDomain`) — dua mode: `{parent_domain_id, label}` (subdomain dari domain manapun se-workspace) atau `{domain}` (domain root baru mandiri). Picker parent lintas-project via `GET .../projects/{project}/workspace-domains` (`ProjectDetailController::workspaceDomains`).

### `project_processes`

Process Supervisor per-project (queue worker, cron, custom). Proses **native** (`is_external=false`) disinkronkan ke `storage/supervisor/conf.d/server_manager_project_{id}.conf` oleh `SupervisorService::syncProject()` (satu file per project, bukan per proses) — sumber kebenarannya adalah `.dlabs/supervisor.yml` di folder project (lihat catatan `.dlabs/*.yml` di bawah), baris tabel ini cuma cache hasil `DlabsConfigService::applySupervisor()`. Proses hasil scan (`is_external=true`) menunjuk ke conf hand-authored di `/opt/homebrew/etc/supervisor.d/` dan bersifat read-only (cuma kolom `port` yang boleh diedit dari app) — proses ini TIDAK pernah ditulis ke `.dlabs/supervisor.yml`.

| Kolom | Tipe | Nullable | Index | Cast | Catatan |
|---|---|---|---|---|---|
| `id` | bigint | no | PK | — | |
| `project_id` | bigint | no | FK→projects, CASCADE | — | |
| `name` | string | no | UNIQUE(project_id, name) | — | |
| `command` | text | no | — | — | |
| `port` | int | yes | — | `integer` | dipakai link ke dropdown target proxy Nginx |
| `is_external` | bool | no | — | `boolean` | default `false`; `true` = hasil `dwebenv:supervisor-scan`, read-only |
| `external_conf_path` | string | yes | — | — | path conf asli (hand-authored), hanya kalau `is_external` |
| `external_program_name` | string | yes | — | — | nama program di conf asli, hanya kalau `is_external` |
| `directory` | string | yes | — | — | default `$project->path` |
| `environment` | json | yes | — | `array` | KV |
| `enabled` | bool | no | — | `boolean` | default `true` |
| `autostart` | bool | no | — | `boolean` | default `false` (controller override jadi `true` kalau tak dikirim) |
| `autorestart` | bool | no | — | `boolean` | default `true` |
| `priority` | int | no | — | `integer` | default `999` |
| `startsecs` | int | no | — | `integer` | default `3`, whitelist UI `[1,3,5,10]` |
| `startretries` | int | no | — | `integer` | default `5`, whitelist UI `[3,5,10]` |
| `stopsignal` | string(10) | no | — | — | default `TERM`, whitelist UI `[TERM,KILL,INT,HUP,QUIT]` |
| `stopwaitsecs` | int | no | — | `integer` | default `10`, whitelist UI `[10,15,30,60]` |
| `numprocs` | int | no | — | `integer` | default `1` |
| `user` | string | yes | — | — | |
| timestamps | — | — | — | — | |

### `dwebenv_project_edges`

Plugin-scoped (migration di `plugins/DWebEnv/database/migrations/`, bukan `database/migrations/` core). Merepresentasikan relasi akses antar-project yang digambar di kanvas graph DWebEnv — tiap row men-generate satu entry `location` di nginx config project `from_project_id` (lihat `DWebEnvNginxSyncService`).

| Kolom | Tipe | Nullable | Index | Catatan |
|---|---|---|---|---|
| `id` | bigint | no | PK | |
| `from_project_id` | bigint | no | FK→projects, CASCADE | Project sumber — nginx config-nya yang di-generate. |
| `to_project_id` | bigint | no | FK→projects, CASCADE; **INDEX** | Project tujuan — dipakai untuk resolve target proxy (`http://{to.domain}`) kalau `target_url` kosong. |
| `kind` | string | no | — | `public_entrypoint` \| `internal_api` \| `proxy`, default `internal_api`. Cuma metadata visual (warna edge), tidak mempengaruhi nginx generation. |
| `nginx_path` | string | yes | UNIQUE(from_project_id, to_project_id, nginx_path) | Location path, mis. `/api`. |
| `target_url` | string | yes | — | Override manual target proxy, kalau kosong fallback ke domain `to_project`. |
| `marker` | uuid | no | UNIQUE | Tag di JSON sidecar nginx (key `_dwebenv_marker` per item `extra_locations`) untuk bedakan location hasil-generate-edge vs manual — lihat `NginxService` di [`30-runtime-paths.md`](30-runtime-paths.md). |
| timestamps | — | — | — | |

### `dwebenv_project_positions`

Plugin-scoped. Posisi node per-project **per-workspace** di kanvas graph (bukan kolom `x`/`y` langsung di `projects`, supaya `projects` core tetap bersih dari concern UI-only).

| Kolom | Tipe | Nullable | Index | Catatan |
|---|---|---|---|---|
| `id` | bigint | no | PK | |
| `workspace_id` | bigint | no | FK→workspaces, CASCADE; UNIQUE(workspace_id, project_id) | |
| `project_id` | bigint | no | FK→projects, CASCADE; **INDEX** | |
| `x` | float | no | — | default `0` |
| `y` | float | no | — | default `0` |
| timestamps | — | — | — | |

### `dwebenv_project_installs`

Plugin-scoped. Histori/status fitur **Installer/Detector stack** (tab "Installer" `ProjectDetail.svelte`) — satu row = satu lokasi (`relative_path`) di dalam project yang pernah/sedang di-scaffold dari preset whitelist (`config/dwebenv-stack-presets.php`). Bukan Cache TTL seperti `DWebEnvOperationJob` — sengaja tabel DB supaya ada audit log yang bertahan. Dipoll HTTP oleh `InstallerPanel.svelte` (bukan MCP — fitur ini scope v1 UI saja).

| Kolom | Tipe | Nullable | Index | Catatan |
|---|---|---|---|---|
| `id` | bigint | no | PK | |
| `project_id` | bigint | no | FK→projects, CASCADE; UNIQUE(project_id, relative_path) | |
| `relative_path` | string | no | — | `''` = root project, selain itu subfolder monorepo (mis. `apps/web`). |
| `preset_key` | string | no | — | Key di `config/dwebenv-stack-presets.php` (mis. `laravel`, `vite-react`). |
| `stack_label` | string | no | — | Label tampilan, denormalized dari preset saat dibuat. |
| `status` | string | no | — | `queued` \| `running` \| `done` \| `failed`. |
| `log` | text | yes | — | stdout+stderr command scaffold, dipotong ~20rb karakter. |
| `error` | text | yes | — | Pesan error kalau `failed`. |
| `started_at` / `finished_at` | timestamp | yes | — | |
| timestamps | — | — | — | |

### `settings`

KV store global (preferensi AI, dashboard).

| Kolom | Tipe | Nullable | Index | Cast |
|---|---|---|---|---|
| `id` | bigint | no | PK | — |
| `key` | string | no | UNIQUE | — |
| `value` | json | yes | — | `array` |
| timestamps | — | — | — | — |

### `users`

Default Laravel auth schema. **Tidak dipakai** (no login). Aman dihapus kalau yakin auth tidak akan diaktifkan.

| Kolom | Tipe | Nullable | Index |
|---|---|---|---|
| `id` | bigint | no | PK |
| `name` | string | no | — |
| `email` | string | no | UNIQUE |
| `email_verified_at` | timestamp | yes | — |
| `password` | string | no | — (hashed) |
| `remember_token` | string | yes | — |
| timestamps | — | — | — |

Plus tabel framework: `password_reset_tokens`, `sessions`, `cache`, `cache_locks`, `jobs`, `job_batches`, `failed_jobs` (dari migration default Laravel — biarkan).

---

## Tabel inti: lisensi & commerce

Tabelnya dimiliki tiga lapis berbeda, dan itu menentukan mana yang ada di node mana:

- **Core** (`database/migrations/`) — `license_*` milik gerbang (`app/Licensing/`) dan `dmarket_orders` milik substrat order (`app/Commerce/`). Ada di **setiap** node.
- **Paket `DMarket`** — `dmarket_catalog_*`, `dmarket_package_*`, `license_bundle_vault`. Ada di setiap node juga (App Store `protected`), tapi pemiliknya paket, bukan inti.
- **Paket `DMarketGoods`** — `dmarket_listings`, `dmarket_merchant_follows`, `dmarket_search_*`, `dmarket_trade_receipts`, `dmarket_order_contacts`. Hanya di node yang memasangnya.
- **Paket `DMarketIssuance`** — `license_approval_journal`. Hanya di mesin penerbit.

Plugin operasional (`DMarketCatalog`, `DMarketOrderApproval`, dst.) hanyalah **wajah UI** di atasnya.

Kolom di sini tidak disalin satu-satu — semantik tiap field (kenapa ada `verify_status`, apa arti `missing_refs`, bagaimana fork ditangani) ada di [`60-licensing/`](60-licensing/README.md), dan bentuk kanoniknya di `app/Licensing/`. Yang perlu dijaga di dokumen ini: **tabel apa saja yang ada dan apa perannya**, supaya sesi baru tak menyangka DB inti masih cuma `projects`+`settings`.

### Rantai lisensi (ingest & verifikasi — ada di SEMUA node)

| Tabel | Peran | Kunci |
|---|---|---|
| `license_issuer_events` | Event terbitkan/renew/revoke/migrate dari penerbit, per-issuer ber-`sequence` + `prev_event_hash` | `event_hash` PK |
| `license_authority_events` | Event otoritas (cert issue/revoke, kebijakan root) ber-`root_epoch` + `root_signatures` | `event_hash` PK |
| `license_checkpoints` | Ringkasan periodik (`authority_heads`/`issuer_heads`/`merkle_root_of_events`) yang ditandatangani | `id` |
| `license_entitlement_cache` | **Turunan**, bukan sumber kebenaran — hasil lipatan event jadi jawaban "boleh/tidak" per `(license_id, product_id, node_pubkey)` | `license_id` |
| `license_bundle_vault` | Simpanan `LicensePayload` per `license_commitment` — dipakai menelusuri rantai saat renew/migrate. **Milik paket `DMarket`**: yang menyimpan payload privat adalah pembeli | `license_commitment` |
| `license_approval_journal` | Write-ahead journal idempotensi persetujuan (`unsigned_payload` → `collected_signatures` → `event_hash`). **Milik paket `DMarketIssuance`** | `request_id` |
| `license_trials` | Masa coba lokal per `(product_id, node_pubkey)`; `mac` mengikat high-water-mark jam → salin-DB & jam-mundur ketahuan, fail-closed | `product_id` |
| `license_gate_snapshots` | Satu baris per hari: keputusan gerbang core mode observasi (`would_block_slugs`, `clock_suspicious`, `stale`/`forked`). Ditulis saat desktop boot, bukan scheduler | `observed_on` |

`status` + `missing_refs` di dua tabel event = mekanisme **quarantine**: objek yang parent-nya belum datang disimpan apa adanya lalu diproses ulang, bukan dibuang.

### Katalog, release, order (commerce)

| Tabel | Peran |
|---|---|
| `dmarket_catalog_products` | Definisi produk ber-tanda-tangan penerbit katalog |
| `dmarket_catalog_offers` | Penawaran penjual atas produk (harga, term, binding signer↔endpoint) |
| `dmarket_orders` | Satu baris per order, `role` buyer/seller; tiap fase protokol disimpan utuh sebagai JSON ber-tanda-tangan (`request_json`…`approved_json`). **Core** (`app/Commerce/`) — dipakai kedua vertikal, jadi ia tak boleh ikut salah satu paket |
| `dmarket_order_contacts` | Alamat kirim barang fisik — punya `purge_after`, sengaja fana |
| `dmarket_package_releases` / `dmarket_package_withdrawals` | Release artifact ber-tanda-tangan release-signer + penarikannya |
| `dmarket_trade_receipts` | Bukti transaksi bersaksi (rating, countersignature) — bahan reputasi |
| `dmarket_listings` / `dmarket_merchant_follows` | Etalase barang fisik antar peer + daftar penjual yang diikuti |
| `dmarket_search_queries` / `dmarket_search_results` | Pencarian menyebar antar peer (`ttl`, `hop`, `expires_at`) — cache jawaban, bukan indeks permanen |

`content_hash` sebagai PK di sebagian besar tabel ini bukan gaya penamaan: objeknya **content-addressed**, jadi ingest ulang dari peer mana pun idempoten dengan sendirinya.

---

## Migration (kronologis) — era projects & DWebEnv

> **Batas daftar ini**: hanya migration sampai 2026-07-22 (era `projects`/DWebEnv), tempat urutan destruktifnya penting untuk dipahami (Stage 8, Fase C, backfill domain). Migration lisensi/commerce sesudahnya **tidak** ditambahkan satu per satu — nilainya rendah dan daftarnya cepat basi; tabel hasilnya dirangkum di [Tabel inti: lisensi & commerce](#tabel-inti-lisensi--commerce), urutan persisnya baca `ls database/migrations/`.

| File | Tujuan |
|---|---|
| `0001_01_01_000000_create_users_table.php` | Default Laravel: users + password_reset_tokens + sessions |
| `0001_01_01_000001_create_cache_table.php` | Default Laravel: cache + cache_locks |
| `0001_01_01_000002_create_jobs_table.php` | Default Laravel: jobs + job_batches + failed_jobs |
| `2026_05_23_164000_create_projects_table.php` | Buat `projects` (id, name, domain UNIQUE, path) |
| `2026_05_23_170356_add_php_and_db_to_projects_table.php` | `+php_version, db_name, db_user, db_password` |
| `2026_05_27_000000_add_database_engine_connection_to_projects_table.php` | `+db_engine` (default mariadb), `db_host`, `db_port` |
| `2026_05_27_010000_create_settings_table.php` | Buat `settings` KV |
| `2026_05_27_011000_add_ai_settings_to_projects_table.php` | `+ai_provider, ai_model, ai_system_message, ai_mcp_endpoints` |
| `2026_05_27_020000_create_project_processes_table.php` | Buat `project_processes` + FK cascade + unique(project_id, name) |
| `2026_06_09_144517_encrypt_existing_project_db_passwords.php` | Migrasi password plaintext lama → encrypted cast |
| `2026_06_09_172046_add_redis_to_projects_table.php` | `+redis_enabled, redis_prefix` |
| `2026_06_11_100000_create_subdomains_table.php` | (legacy) Buat `subdomains` — digantikan oleh 3 migration berikut |
| `2026_06_11_110000_add_parent_id_and_label_to_projects_table.php` | `+parent_id` (FK self-ref, restrict), `+label`, unique(parent_id, label) |
| `2026_06_11_110001_migrate_subdomains_to_projects.php` | Migrasi data `subdomains` → `projects` dengan parent_id |
| `2026_06_11_110002_drop_subdomains_table.php` | Drop tabel `subdomains` |
| `2026_07_14_050305_add_description_to_projects_table.php` | `+description` (nullable text) |
| `2026_07_14_050452_make_domain_and_path_nullable_on_projects_table.php` | `domain`/`path` jadi nullable (pakai `->change()`, butuh `doctrine/dbal`) |
| **Plugin-scoped** (`plugins/DWebEnv/database/migrations/`, di-load via `DWebEnvServiceProvider::boot()`) | |
| `2026_07_14_050305_create_workspaces_table.php` | Buat `workspaces` (slug UNIQUE, name, description). **Pindah dari core ke plugin 2026-07-16** (Workspace = milik DWebEnv). |
| `2026_07_14_050306_add_workspace_id_to_projects_table.php` | `+workspace_id` di `projects` (FK→workspaces, nullable). Pindah ke plugin 2026-07-16. |
| `2026_07_14_050306_backfill_default_workspace.php` | Data migration: insert workspace `default`, assign semua project existing. Pindah ke plugin 2026-07-16. |
| `2026_07_15_000614_add_icon_path_to_workspaces_table.php` | `+icon_path` di `workspaces`. Pindah ke plugin 2026-07-16. |
| `2026_07_14_050400_create_dwebenv_project_edges_table.php` | Buat `dwebenv_project_edges` |
| `2026_07_14_050401_create_dwebenv_project_positions_table.php` | Buat `dwebenv_project_positions` |
| `2026_07_14_130000_create_dwebenv_project_domains_table.php` | Buat `dwebenv_project_domains` (`project_id`, `domain` UNIQUE, `is_primary`) + backfill dari `projects.domain` |
| `2026_07_15_010554_add_icon_and_hero_image_to_projects_table.php` | `projects` `+icon_path, hero_image_path` |
| `2026_07_15_053624_add_document_root_to_projects_table.php` | `projects` `+document_root, ssl_enabled, ssl_cert_path, ssl_key_path` — kolomnya didrop lagi oleh `2026_07_15_073639_drop_legacy_domain_columns_from_projects_table.php` di bawah |
| `2026_07_15_053700_add_nginx_settings_to_dwebenv_project_domains_table.php` | `dwebenv_project_domains` `+document_root, ssl_enabled, ssl_cert_path, ssl_key_path` |
| `2026_07_15_071539_add_parent_domain_id_to_dwebenv_project_domains_table.php` | `dwebenv_project_domains` `+parent_domain_id` (self-FK nullable, `nullOnDelete`) |
| `2026_07_15_071540_backfill_dwebenv_project_domains_from_projects.php` | Data migration jaring-pengaman: pastikan tiap `projects.domain` NOT NULL punya row matching di `dwebenv_project_domains` (root) |
| `2026_07_15_073639_drop_is_primary_from_dwebenv_project_domains_table.php` (plugin) | **SUDAH jalan** — drop kolom `is_primary` (Stage 8). |
| `2026_07_15_073639_drop_legacy_domain_columns_from_projects_table.php` (**core** `database/migrations/`) | **SUDAH jalan** — drop `domain, document_root, ssl_enabled, ssl_cert_path, ssl_key_path, parent_id, label` dari `projects` (Stage 8, destruktif; idempoten karena percobaan sebelumnya sempat gagal separuh jalan di SQLite table-rebuild). |
| `2026_07_15_095613_add_types_to_projects_table.php` | `projects` `+types` (json, tag jenis project) |
| `2026_07_15_114339_add_processes_paused_to_projects_table.php` | `projects` `+processes_paused` (boolean) — kolomnya didrop lagi oleh `2026_07_21_172157` di bawah |
| `2026_07_18_090000_move_workspace_id_to_dwebenv_link_table.php` (plugin) | Buat tabel link `dwebenv_workspace_project`, salin data dari `projects.workspace_id`, lalu **drop kolom + FK `workspace_id`** dari `projects` (core lepas FK ke tabel plugin). Reversibel. |
| `2026_07_18_100000_add_indexes_to_dwebenv_foreign_keys.php` (plugin) | Tambah **6 index FK** DWebEnv (SQLite tak auto-index FK): `dwebenv_project_domains.project_id` & `.parent_domain_id`, `dwebenv_project_edges.to_project_id`, `dwebenv_project_positions.project_id`, `dwebenv_workspace_project.workspace_id`, `dwebenv_project_databases.project_id`. Idempoten + SQLite-safe (nama index eksplisit). |
| `2026_07_21_074358_add_parent_id_to_workspaces_table.php` (plugin) | `workspaces` `+parent_id` (self-FK nullable, `nullOnDelete`) — workspace jadi berhierarki. |
| `2026_07_21_132246_add_slug_to_projects_table.php` | `projects` `+slug` (UNIQUE, backfill dari `name` lama), memisahkan label tampilan (`name`) dari identitas teknis folder/domain (`slug`). |
| `2026_07_21_172157_drop_processes_paused_from_projects_table.php` | Drop `processes_paused` dari `projects` — kolomnya tidak ada lagi. |
| `2026_07_22_120000_create_dwebenv_project_installs_table.php` (plugin) | Buat `dwebenv_project_installs` (fitur Installer/Detector stack — lihat tabel di atas). |

---

## Catatan

- **Encrypted cast** (`db_password`) memakai Laravel app key. Kalau `.env` `APP_KEY` hilang/diganti, password project tidak bisa di-decrypt — harus reset via route `projects.database.reset`.
- **JSON cast** (`ai_mcp_endpoints`, `environment`, `settings.value`) selalu di-serialize array PHP. Jangan tulis raw JSON string lewat model.
- **SQLite** = single-file. Backup = copy `database/database.sqlite`.
- **Delete project**: project flat, tidak ada blocking "hapus child dulu". `ProjectService::delete()` loop semua `dwebenv_project_domains` milik project (lepas anak lintas-project dulu → `parent_domain_id = null`, bersihkan nginx config + hosts entry, hapus row), baru hapus DB & project-nya — bukan DB cascade murni, karena file nginx/hosts perlu dibersihkan manual. Folder project **tidak** dihapus (data preservation). Ini satu-satunya jalur cleanup, dipanggil dari `DWebEnvProjectController::destroy`.
- **Cascade delete**: hapus `Project` via Eloquent `delete()` otomatis hapus `ProjectProcess` & `dwebenv_project_domains` relasi (cascade di DB, `project_id` FK). `dwebenv_project_domains.parent_domain_id` pakai `nullOnDelete` — hapus satu domain melepas anaknya jadi root, tidak cascade. Cascade yang sama (CASCADE via `project_id`) berlaku ke `dwebenv_project_edges` (dari & ke), `dwebenv_project_positions`, dan `dwebenv_workspace_project`.
- **Asosiasi workspace lewat tabel link `dwebenv_workspace_project`** (tidak ada kolom `projects.workspace_id`). `project_id` UNIQUE menjaga satu workspace per project; keharusan "punya workspace" ditegakkan di validasi controller DWebEnv (`WorkspaceController`/`DWebEnvProjectController`, `required|exists:workspaces,id`), bukan constraint DB.
- **`doctrine/dbal` jadi dependency** (`composer.json`) — dibutuhkan untuk `Schema::table()->column()->change()` di migration manapun yang mengubah kolom existing (nullable, tipe, dst).
- **`.dlabs/*.yml` = source-of-truth Nginx/Supervisor/Database per-project.** Tiap project punya folder `.dlabs/` (lazy, ikut `git` project) berisi `nginx.yml`/`supervisor.yml`/`database.yml`. Tabel `dwebenv_project_domains`, `project_processes` (native), `dwebenv_project_databases`, dan kolom `db_*` di `projects` adalah **cache** hasil reconcile (`App\Plugins\DWebEnv\Services\DlabsConfigService::applyNginx()`/`applySupervisor()`/`applyDatabase()`) — bukan ditulis langsung dari form UI (UI mutasi yml dulu, baru apply). `db_password` (satu-satunya secret di alur ini) TIDAK PERNAH ditulis ke yml, tetap kolom DB `encrypted`+`$hidden`. Reconcile hapus-otomatis (yml tak lagi menyebut entry lama → dihapus) cuma berlaku Nginx & Supervisor; Database TIDAK auto-drop (cegah data loss dari sekadar edit yml). Detail: `plugins/DWebEnv/README.md` baris "`.dlabs/*.yml` = source-of-truth ...".
