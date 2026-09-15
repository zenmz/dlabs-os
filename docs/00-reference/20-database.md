# Database Schema

Skema DB internal app (SQLite di `database/database.sqlite`). Sumber kebenaran: berkas migration + model. Kalau ada konflik dengan dokumen ini, migration/model menang.

**Migration hidup di EMPAT tempat** (semuanya masuk satu berkas SQLite yang sama — tabel `migrations` bersifat global, jadi urutan nama berkas lintas-folder tetap berarti):

| Lokasi | Pemilik | Di-load oleh |
|---|---|---|
| `database/migrations/` | inti (termasuk `app/Licensing/` dan `app/Commerce/`) | Laravel default |
| `plugins/{Nama}/database/migrations/` | plugin | `{Nama}ServiceProvider::boot()` |
| `widgets/{Nama}/database/migrations/` | widget | provider widget |
| `plugins/DMarketIssuance/database/migrations/` | paket headless sisi penerbit: `license_approval_journal` | `DMarketIssuanceServiceProvider` |

**Dokumen ini memetakan tabel INTI saja, kolom-per-kolom.** Tabel milik plugin/widget tinggal di
dokumen paketnya masing-masing (ADR-047) — mis. `workspaces`, `project_processes`, dan seluruh
`dwebenv_*` ada di [`plugins/DWebEnv/docs/10-skema-data.md`](../../plugins/DWebEnv/docs/10-skema-data.md).
Alasannya sama dengan larangan enumerasi plugin di [`00-naming-convention.md`](../00-naming-convention.md):
daftar manual cepat basi, dan paket yang di-clone sendiri harus membawa pengetahuannya.

**Bagaimana paket menempel ke tabel inti.** Tabel plugin menggantung ke `projects` lewat FK
`project_id`; relasi dari sisi model inti **tidak** ditulis di `App\Models\Project`, melainkan
didaftarkan paket lewat `Project::resolveRelationUsing()` di providernya. Karena itu `projects`
tak punya satu pun FK ke tabel milik plugin — termasuk asosiasi workspace, yang hidup di tabel
link `dwebenv_workspace_project` milik DWebEnv, bukan kolom `projects.workspace_id`.

---

## ERD

```mermaid
erDiagram
    SETTINGS {
        string key UK
        json value
    }
    USERS {
        string email UK
        string password
    }

    PROJECTS {
        bigint id PK
        string name
        string slug UK
        text description
        json types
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
    }
```

`PROJECTS` adalah tabel bersama: ia inti, tapi yang memakainya paket — DWebEnv (provisioning
web-env) dan DCode (`dcode_tasks.project_id`). Karena itu ia tinggal di inti walau tak ada fitur
inti yang menampilkannya sendiri; baris `projects` dibuat **lazy**, saat pekerjaan pertama masuk
untuk sebuah repo (ADR-033). `USERS` & `SETTINGS` standalone — tak ada relasi yang dipakai;
`USERS` default Laravel tapi auth tidak aktif (single-user, localhost).

---

## Tabel

### `projects`

Entitas inti, **flat** — tidak ada hierarki project-ke-project. Domain, asosiasi workspace, dan process Supervisor bukan kolom di sini: semuanya tabel milik DWebEnv yang menggantung lewat FK `project_id` ([`plugins/DWebEnv/docs/10-skema-data.md`](../../plugins/DWebEnv/docs/10-skema-data.md)), supaya `projects` inti 0-dependency ke tabel plugin.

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
| `db_password` | string | yes | — | `encrypted` + `$hidden` | dekrip via Laravel app key, tidak pernah muncul plaintext di response JSON. TIDAK PERNAH ditulis ke berkas `.dlabs/*.yml` per-project milik DWebEnv (lihat catatannya di [`plugins/DWebEnv/docs/10-skema-data.md`](../../plugins/DWebEnv/docs/10-skema-data.md)). |
| `redis_enabled` | bool | no | — | `boolean` | default `false` |
| `redis_prefix` | string | yes | — | — | accessor `redisPrefix()` menambah `:` di akhir |
| `created_at`, `updated_at` | timestamp | — | — | — | |

**Helper di model** (`app/Models/Project.php`): `hasDatabase()`, `hasRedis()`, `redisPrefix()`, `getDomainUrlAttribute()`, `getDbEngineLabelAttribute()`. Model inti tidak mendeklarasikan satu pun relasi ke tabel plugin: `domains()`, `rootDomain()`, `workspaces()`, dan `processes()` didaftarkan DWebEnv lewat `Project::resolveRelationUsing()` di providernya. Accessor `getDomainAttribute()` (dari `$appends`) menjawab lewat interface `App\Contracts\ProjectDomainResolver` — implementasinya milik DWebEnv, dan tanpa plugin itu terpasang jawabannya `null`. Satu project bisa punya lebih dari satu domain root, jadi kode baru membaca `project.domains` (array dari endpoint detail), bukan accessor tunggal ini.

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

## Migration inti (kronologis)

> **Batas daftar ini**: hanya migration `database/migrations/` yang membentuk `projects` dan
> `settings`, tempat urutan destruktifnya penting untuk dipahami. Migration lisensi/commerce
> **tidak** didaftar satu per satu — nilainya rendah dan daftarnya cepat basi; tabel hasilnya
> dirangkum di [Tabel inti: lisensi & commerce](#tabel-inti-lisensi--commerce), urutan persisnya
> baca `ls database/migrations/`. Migration milik paket ada di dokumen paketnya.

| File | Tujuan |
|---|---|
| `0001_01_01_000000_create_users_table.php` | Default Laravel: users + password_reset_tokens + sessions |
| `0001_01_01_000001_create_cache_table.php` | Default Laravel: cache + cache_locks |
| `0001_01_01_000002_create_jobs_table.php` | Default Laravel: jobs + job_batches + failed_jobs |
| `2026_05_23_164000_create_projects_table.php` | Buat `projects` (id, name, domain UNIQUE, path) |
| `2026_05_23_170356_add_php_and_db_to_projects_table.php` | `+php_version, db_name, db_user, db_password` |
| `2026_05_27_000000_add_database_engine_connection_to_projects_table.php` | `+db_engine` (default mariadb), `db_host`, `db_port` |
| `2026_05_27_010000_create_settings_table.php` | Buat `settings` KV |
| `2026_05_27_011000_add_ai_settings_to_projects_table.php` | `+ai_provider, ai_model, ai_system_message, ai_mcp_endpoints` — keempatnya didrop lagi oleh `2026_09_15_100000` di bawah |
| `2026_06_09_144517_encrypt_existing_project_db_passwords.php` | Migrasi password plaintext lama → encrypted cast |
| `2026_06_09_172046_add_redis_to_projects_table.php` | `+redis_enabled, redis_prefix` |
| `2026_06_11_100000_create_subdomains_table.php` | (legacy) Buat `subdomains` — digantikan oleh 3 migration berikut |
| `2026_06_11_110000_add_parent_id_and_label_to_projects_table.php` | `+parent_id` (FK self-ref, restrict), `+label`, unique(parent_id, label) |
| `2026_06_11_110001_migrate_subdomains_to_projects.php` | Migrasi data `subdomains` → `projects` dengan parent_id |
| `2026_06_11_110002_drop_subdomains_table.php` | Drop tabel `subdomains` |
| `2026_07_14_050305_add_description_to_projects_table.php` | `+description` (nullable text) |
| `2026_07_14_050452_make_domain_and_path_nullable_on_projects_table.php` | `domain`/`path` jadi nullable (pakai `->change()`, butuh `doctrine/dbal`) |
| `2026_07_15_010554_add_icon_and_hero_image_to_projects_table.php` | `projects` `+icon_path, hero_image_path` |
| `2026_07_15_053624_add_document_root_to_projects_table.php` | `projects` `+document_root, ssl_enabled, ssl_cert_path, ssl_key_path` — kolomnya didrop lagi oleh `2026_07_15_073639_drop_legacy_domain_columns_from_projects_table.php` di bawah |
| `2026_07_15_073639_drop_legacy_domain_columns_from_projects_table.php` | drop `domain, document_root, ssl_enabled, ssl_cert_path, ssl_key_path, parent_id, label` dari `projects` (Stage 8, destruktif; idempoten karena percobaan sebelumnya sempat gagal separuh jalan di SQLite table-rebuild). |
| `2026_07_15_095613_add_types_to_projects_table.php` | `projects` `+types` (json, tag jenis project) |
| `2026_07_15_114339_add_processes_paused_to_projects_table.php` | `projects` `+processes_paused` (boolean) — kolomnya didrop lagi oleh `2026_07_21_172157` di bawah |
| `2026_07_21_132246_add_slug_to_projects_table.php` | `projects` `+slug` (UNIQUE, backfill dari `name` lama), memisahkan label tampilan (`name`) dari identitas teknis folder/domain (`slug`). |
| `2026_07_21_172157_drop_processes_paused_from_projects_table.php` | Drop `processes_paused` dari `projects` — kolomnya tidak ada lagi. |
| `2026_09_15_100000_drop_ai_columns_from_projects_table.php` | Drop `ai_provider, ai_model, ai_system_message, ai_mcp_endpoints` — sisa config AI per-project dari admin lama, tanpa pembaca. |

---

## Catatan

- **Encrypted cast** (`db_password`) memakai Laravel app key. Kalau `.env` `APP_KEY` hilang/diganti, password project tidak bisa di-decrypt — harus reset via route `projects.database.reset`.
- **JSON cast** (`types`, `settings.value`) selalu di-serialize array PHP. Jangan tulis raw JSON string lewat model.
- **SQLite** = single-file. Backup = copy `database/database.sqlite`.
- **`doctrine/dbal` jadi dependency** (`composer.json`) — dibutuhkan untuk `Schema::table()->column()->change()` di migration manapun yang mengubah kolom existing (nullable, tipe, dst).
